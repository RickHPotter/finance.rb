use chrono::{Datelike, NaiveDate, NaiveDateTime};
use finance_domain::{
    AuditEventKind, AuditSource, MessageActionKind, MessageActionState, MessageKind,
    MutationSource, parse_actionable_headers, validate_action_transition,
};
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::audits::{
    BeginAuditOperationInput, RecordAuditVersionInput, begin_audit_operation_tx,
    record_audit_version_tx,
};
use crate::repos::cash_transactions::{
    collect_tx_allocation_ids_tx, recalculate_context_balances_tx, sync_cash_tx_rollups_tx,
    sync_category_and_entity_rollups_tx, sync_exchange_projection_back_to_source_tx,
    sync_user_bank_account_counters_tx,
};
use crate::repos::exchanges::ExchangeRecord;

#[derive(Debug, Clone)]
pub struct ActionableMessageOutcome {
    pub message_id: i64,
    pub action: MessageActionKind,
    pub outcome: String,
    pub resulting_state: String,
    pub error_code: Option<String>,
    pub audit_operation_id: Option<Uuid>,
    pub local_cash_transaction_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageActionError {
    ConversationNotFound,
    MessageNotFound,
    HumanMessageNotActionable,
    WrongRecipient,
    WrongContext,
    InvalidPayload,
    StateUnavailable,
    PaidHistoryLocked,
}

#[derive(Debug, FromRow)]
struct ActionableMsgRow {
    id: i64,
    conversation_id: i64,
    user_id: i64,
    kind: String,
    action_state: Option<String>,
    headers: Option<String>,
    reference_transactable_type: Option<String>,
    reference_transactable_id: Option<i64>,
    audit_operation_id: Option<Uuid>,
    friendship_id: Option<i64>,
    scenario_key: Option<String>,
}

#[derive(Debug, FromRow)]
struct FriendshipLinkRow {
    friendship_id: i64,
    sender_id: i64,
    friend_id: i64,
    state: String,
    policies: Value,
}

#[derive(Debug, FromRow)]
struct ReplayInstallment {
    number: i32,
    date: NaiveDateTime,
    month: i32,
    year: i32,
    price: i32,
    paid: Option<bool>,
}

pub(crate) struct FriendNotificationParams<'a> {
    pub sender_id: i64,
    pub sender_context_id: i64,
    pub entity_id: i64,
    pub transactable_type: &'a str,
    pub transactable_id: i64,
    pub description: &'a str,
    pub exchanges: &'a [ExchangeRecord],
    pub action: &'a str,
    pub op_id: Uuid,
    pub intent: Option<&'a str>,
    pub parent_date: Option<NaiveDateTime>,
    pub parent_paid: bool,
}

pub(crate) async fn emit_friend_exchange_notification_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    params: &FriendNotificationParams<'_>,
) -> Result<(), DbError> {
    let link = sqlx::query_as::<_, FriendshipLinkRow>(
        "SELECT f.id AS friendship_id, f.user_id AS sender_id, f.friend_id, f.state, f.policies \
         FROM entities e \
         JOIN friendships f ON f.id = e.friendship_id \
         WHERE e.id = $1 AND e.user_id = $2 LIMIT 1",
    )
    .bind(params.entity_id)
    .bind(params.sender_id)
    .fetch_optional(&mut **tx)
    .await?;

    let Some(link) = link else {
        return Ok(());
    };
    if link.state != "accepted" {
        return Ok(());
    }

    let friend_user_id = if link.sender_id == params.sender_id {
        link.friend_id
    } else {
        link.sender_id
    };

    let scenario_key: Option<String> = sqlx::query_scalar(
        "SELECT scenario_key FROM contexts WHERE id = $1 LIMIT 1",
    )
    .bind(params.sender_context_id)
    .fetch_optional(&mut **tx)
    .await?
    .flatten();

    let Some(recipient_context_id) =
        resolve_recipient_context_tx(tx, friend_user_id, scenario_key.as_deref()).await?
    else {
        return Ok(());
    };

    let conv_id = ensure_friend_conversation_tx(
        tx,
        params.sender_id,
        friend_user_id,
        link.friendship_id,
        scenario_key.as_deref(),
    )
    .await?;

    let receiver_first_name: Option<String> = sqlx::query_scalar(
        "SELECT first_name FROM user_profiles WHERE user_id = $1 LIMIT 1",
    )
    .bind(friend_user_id)
    .fetch_optional(&mut **tx)
    .await?
    .flatten();

    let new_msg_id =
        insert_notification_message_tx(tx, conv_id, params, receiver_first_name.as_deref()).await?;

    let auto_accept = link
        .policies
        .get("auto_accept_actionable_messages")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if auto_accept {
        let msg_row = fetch_actionable_msg_tx(tx, conv_id, new_msg_id).await?;
        let _ = apply_message_tx(tx, &msg_row, friend_user_id, recipient_context_id, "automatic").await?;
    }

    Ok(())
}

pub(crate) struct SharedStructureUpdateParams<'a> {
    pub sender_id: i64,
    pub sender_context_id: i64,
    pub receiver_id: i64,
    pub receiver_context_id: i64,
    pub friendship_id: i64,
    pub friendship_policies: &'a Value,
    pub reference_transactable_type: &'a str,
    pub reference_transactable_id: i64,
    pub target_cash_transaction_id: i64,
    pub description: &'a str,
    pub installments: &'a [(i32, NaiveDateTime, i32, i32, i32, bool)],
    pub op_id: Uuid,
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn emit_shared_structure_update_notification_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    params: &SharedStructureUpdateParams<'_>,
) -> Result<(), DbError> {
    let scenario_key: Option<String> =
        sqlx::query_scalar("SELECT scenario_key FROM contexts WHERE id = $1 LIMIT 1")
            .bind(params.sender_context_id)
            .fetch_optional(&mut **tx)
            .await?
            .flatten();

    let conv_id = ensure_friend_conversation_tx(
        tx,
        params.sender_id,
        params.receiver_id,
        params.friendship_id,
        scenario_key.as_deref(),
    )
    .await?;

    let receiver_first_name: Option<String> =
        sqlx::query_scalar("SELECT first_name FROM user_profiles WHERE user_id = $1 LIMIT 1")
            .bind(params.receiver_id)
            .fetch_optional(&mut **tx)
            .await?
            .flatten();

    let mirrored_installments: Vec<Value> = params
        .installments
        .iter()
        .map(|(number, dt, month, year, price, paid)| {
            json!({
                "number": number,
                "date": dt.format("%Y-%m-%dT%H:%M:%S").to_string(),
                "month": month,
                "year": year,
                "price": price,
                "paid": paid,
            })
        })
        .collect();
    let total_price: i64 = params.installments.iter().map(|i| i64::from(i.4)).sum();
    let first_date = params.installments.first().map_or_else(
        || "2027-01-01T12:00:00".to_owned(),
        |i| i.1.format("%Y-%m-%dT%H:%M:%S").to_string(),
    );
    let headers_json = json!({
        "version": "message_notification_v2",
        "event": {
            "action": "update",
            "receiver_first_name": receiver_first_name,
            "transaction_type": params.reference_transactable_type,
            "details": {
                "transaction_label": "Cash Transaction",
                "description": params.description,
                "date": first_date,
                "price": total_price,
                "installments_count": mirrored_installments.len(),
                "installments": mirrored_installments,
            },
        },
        "replay": {
            "target_cash_transaction_id": params.target_cash_transaction_id,
            "description": params.description,
            "date": first_date,
            "price": total_price,
            "exchanges": mirrored_installments,
        }
    });

    let new_msg_id: i64 = sqlx::query_scalar(
        "INSERT INTO messages \
            (conversation_id, user_id, body, headers, kind, action_state, \
             reference_transactable_type, reference_transactable_id, audit_operation_id, \
             auto_applied, created_at, updated_at) \
         VALUES \
            ($1, $2, 'notification:update', $3, $4, 'pending', $5, $6, $7, false, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(conv_id)
    .bind(params.sender_id)
    .bind(headers_json.to_string())
    .bind(MessageKind::TransactionNotification.as_str())
    .bind(params.reference_transactable_type)
    .bind(params.reference_transactable_id)
    .bind(params.op_id)
    .fetch_one(&mut **tx)
    .await?;

    sqlx::query(
        "UPDATE messages SET superseded_by_id = $1, action_state = 'expired', updated_at = NOW() \
         WHERE conversation_id = $2 AND id < $1 AND superseded_by_id IS NULL \
           AND reference_transactable_type = $3 AND reference_transactable_id = $4 \
           AND action_state IN ('pending', 'failed', 'unavailable')",
    )
    .bind(new_msg_id)
    .bind(conv_id)
    .bind(params.reference_transactable_type)
    .bind(params.reference_transactable_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query("UPDATE conversations SET last_message_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(conv_id)
        .execute(&mut **tx)
        .await?;

    let auto_accept = params
        .friendship_policies
        .get("auto_accept_actionable_messages")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if auto_accept {
        let msg_row = fetch_actionable_msg_tx(tx, conv_id, new_msg_id).await?;
        let _ = apply_message_tx(
            tx,
            &msg_row,
            params.receiver_id,
            params.receiver_context_id,
            "automatic",
        )
        .await?;
    }

    Ok(())
}

pub(crate) struct PaidStateSyncNotificationParams<'a> {
    pub sender_id: i64,
    pub sender_context_id: i64,
    pub receiver_id: i64,
    pub friendship_id: i64,
    pub reference_transactable_type: &'a str,
    pub reference_transactable_id: i64,
    pub description: &'a str,
    pub installment_number: i32,
    pub installments_count: i32,
    pub date: NaiveDateTime,
    pub paid: bool,
}

pub(crate) async fn emit_paid_state_sync_notification_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    params: &PaidStateSyncNotificationParams<'_>,
) -> Result<(), DbError> {
    let scenario_key: Option<String> =
        sqlx::query_scalar("SELECT scenario_key FROM contexts WHERE id = $1 LIMIT 1")
            .bind(params.sender_context_id)
            .fetch_optional(&mut **tx)
            .await?
            .flatten();

    let conv_id = ensure_friend_conversation_tx(
        tx,
        params.sender_id,
        params.receiver_id,
        params.friendship_id,
        scenario_key.as_deref(),
    )
    .await?;

    let receiver_first_name: Option<String> =
        sqlx::query_scalar("SELECT first_name FROM user_profiles WHERE user_id = $1 LIMIT 1")
            .bind(params.receiver_id)
            .fetch_optional(&mut **tx)
            .await?
            .flatten();

    let headers_json = json!({
        "version": "message_paid_state_v1",
        "event": {
            "action": if params.paid { "paid" } else { "unpaid" },
            "receiver_first_name": receiver_first_name,
            "transaction_type": params.reference_transactable_type,
            "details": {
                "transaction_label": "Cash Transaction",
                "description": params.description,
                "installment_number": params.installment_number,
                "installments_count": params.installments_count,
                "date": params.date.format("%Y-%m-%dT%H:%M:%S").to_string(),
                "paid": params.paid,
            }
        }
    });
    let headers_str = headers_json.to_string();

    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM messages \
         WHERE conversation_id = $1 AND body = 'notification:paid_state' \
           AND headers = $2 AND reference_transactable_type = $3 \
           AND reference_transactable_id = $4)",
    )
    .bind(conv_id)
    .bind(&headers_str)
    .bind(params.reference_transactable_type)
    .bind(params.reference_transactable_id)
    .fetch_one(&mut **tx)
    .await?;
    if exists {
        return Ok(());
    }

    sqlx::query(
        "INSERT INTO messages \
            (conversation_id, user_id, body, headers, kind, action_state, \
             reference_transactable_type, reference_transactable_id, \
             auto_applied, created_at, updated_at) \
         VALUES \
            ($1, $2, 'notification:paid_state', $3, $4, 'pending', $5, $6, false, NOW(), NOW())",
    )
    .bind(conv_id)
    .bind(params.sender_id)
    .bind(&headers_str)
    .bind(MessageKind::PaidStateSync.as_str())
    .bind(params.reference_transactable_type)
    .bind(params.reference_transactable_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query("UPDATE conversations SET last_message_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(conv_id)
        .execute(&mut **tx)
        .await?;

    Ok(())
}

#[allow(clippy::too_many_lines)]
async fn insert_notification_message_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    conv_id: i64,
    params: &FriendNotificationParams<'_>,
    receiver_first_name: Option<&str>,
) -> Result<i64, DbError> {
    let mirrored_exchanges: Vec<Value> = params
        .exchanges
        .iter()
        .map(|e| {
            json!({
                "number": e.number,
                "date": e.date.format("%Y-%m-%dT%H:%M:%S").to_string(),
                "month": e.month,
                "year": e.year,
                "price": -e.price,
            })
        })
        .collect();
    let mirrored_total: i64 = params.exchanges.iter().map(|e| i64::from(-e.price)).sum();
    let first_date = params.exchanges.first().map_or_else(
        || "2027-01-01T12:00:00".to_owned(),
        |e| e.date.format("%Y-%m-%dT%H:%M:%S").to_string(),
    );
    let tx_label = if params.transactable_type == "CardTransaction" {
        "Card Transaction"
    } else {
        "Cash Transaction"
    };
    let event_json = json!({
        "action": params.action,
        "receiver_first_name": receiver_first_name,
        "transaction_type": params.transactable_type,
        "details": {
            "transaction_label": tx_label,
            "description": params.description,
            "date": first_date,
            "price": mirrored_total,
            "installments_count": mirrored_exchanges.len(),
            "installments": mirrored_exchanges,
        },
    });

    let headers_json = if params.action == "destroy" {
        json!({
            "version": "message_notification_v2",
            "event": event_json,
        })
    } else if params.transactable_type == "CashTransaction" && params.intent == Some("loan") {
        let loan_price: i64 = params.exchanges.iter().map(|e| i64::from(e.price)).sum();
        let parent_date_str = params.parent_date.map_or_else(
            || first_date.clone(),
            |d| d.format("%Y-%m-%dT%H:%M:%S").to_string(),
        );
        json!({
            "version": "message_notification_v2",
            "event": event_json,
            "intent": "loan",
            "replay": {
                "description": params.description,
                "date": parent_date_str,
                "parent_date": parent_date_str,
                "parent_paid": params.parent_paid,
                "loan_price": loan_price,
                "price": loan_price,
                "intent": "loan",
                "exchanges": mirrored_exchanges,
            }
        })
    } else {
        json!({
            "version": "message_notification_v2",
            "event": event_json,
            "intent": params.intent,
            "replay": {
                "description": params.description,
                "date": first_date,
                "price": mirrored_total,
                "intent": params.intent,
                "exchanges": mirrored_exchanges,
            }
        })
    };

    let msg_kind = if params.action == "destroy" {
        MessageKind::TransactionDestroyNotification
    } else {
        MessageKind::TransactionNotification
    };

    let new_msg_id: i64 = sqlx::query_scalar(
        "INSERT INTO messages \
            (conversation_id, user_id, body, headers, kind, action_state, \
             reference_transactable_type, reference_transactable_id, audit_operation_id, \
             auto_applied, created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, $5, 'pending', $6, $7, $8, false, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(conv_id)
    .bind(params.sender_id)
    .bind(format!("notification:{}", params.action))
    .bind(headers_json.to_string())
    .bind(msg_kind.as_str())
    .bind(params.transactable_type)
    .bind(params.transactable_id)
    .bind(params.op_id)
    .fetch_one(&mut **tx)
    .await?;

    sqlx::query(
        "UPDATE messages SET superseded_by_id = $1, action_state = 'expired', updated_at = NOW() \
         WHERE conversation_id = $2 AND id < $1 AND superseded_by_id IS NULL \
           AND reference_transactable_type = $3 AND reference_transactable_id = $4 \
           AND action_state IN ('pending', 'failed', 'unavailable')",
    )
    .bind(new_msg_id)
    .bind(conv_id)
    .bind(params.transactable_type)
    .bind(params.transactable_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query("UPDATE conversations SET last_message_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(conv_id)
        .execute(&mut **tx)
        .await?;

    Ok(new_msg_id)
}

pub async fn perform_message_action(
    pool: &PgPool,
    actor_id: i64,
    context_id: i64,
    conversation_public_id: Uuid,
    message_id: i64,
    action: MessageActionKind,
) -> Result<Result<ActionableMessageOutcome, MessageActionError>, DbError> {
    perform_message_action_with_initiator(
        pool,
        actor_id,
        context_id,
        conversation_public_id,
        message_id,
        action,
        "manual",
    )
    .await
}

#[allow(clippy::too_many_lines)]
pub async fn perform_message_action_with_initiator(
    pool: &PgPool,
    actor_id: i64,
    context_id: i64,
    conversation_public_id: Uuid,
    message_id: i64,
    action: MessageActionKind,
    initiator: &str,
) -> Result<Result<ActionableMessageOutcome, MessageActionError>, DbError> {
    let Some(conv_id) = sqlx::query_scalar::<_, i64>(
        "SELECT c.id FROM conversations c \
         JOIN conversation_participants cp ON cp.conversation_id = c.id \
         WHERE c.public_id = $1 AND cp.user_id = $2 LIMIT 1",
    )
    .bind(conversation_public_id)
    .bind(actor_id)
    .fetch_optional(pool)
    .await?
    else {
        return Ok(Err(MessageActionError::ConversationNotFound));
    };

    let mut tx = pool.begin().await?;
    let Some(msg) = sqlx::query_as::<_, ActionableMsgRow>(
        "SELECT m.id, m.conversation_id, m.user_id, m.kind, m.action_state, m.headers, \
                m.reference_transactable_type, m.reference_transactable_id, m.audit_operation_id, \
                c.friendship_id, c.scenario_key \
         FROM messages m \
         JOIN conversations c ON c.id = m.conversation_id \
         WHERE m.conversation_id = $1 AND m.id = $2 LIMIT 1 FOR UPDATE",
    )
    .bind(conv_id)
    .bind(message_id)
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(Err(MessageActionError::MessageNotFound));
    };

    if msg.kind == MessageKind::Human.as_str() {
        return Ok(Err(MessageActionError::HumanMessageNotActionable));
    }
    if msg.user_id == actor_id {
        return Ok(Err(MessageActionError::WrongRecipient));
    }
    if !context_matches_scenario_tx(&mut tx, actor_id, context_id, msg.scenario_key.as_deref()).await? {
        return Ok(Err(MessageActionError::WrongContext));
    }

    let current_state = msg
        .action_state
        .as_deref()
        .and_then(MessageActionState::parse)
        .unwrap_or(MessageActionState::Pending);

    // Idempotent retry if already succeeded for this action & state
    if matches!(
        (action, current_state),
        (MessageActionKind::Apply, MessageActionState::Accepted)
            | (MessageActionKind::Reject, MessageActionState::Rejected)
            | (MessageActionKind::Revert, MessageActionState::Reverted)
    ) {
        return Ok(Ok(ActionableMessageOutcome {
            message_id: msg.id,
            action,
            outcome: "idempotent".to_owned(),
            resulting_state: current_state.as_str().to_owned(),
            error_code: None,
            audit_operation_id: msg.audit_operation_id,
            local_cash_transaction_id: None,
        }));
    }

    if action == MessageActionKind::Acknowledge {
        let already_acked: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM message_actions \
             WHERE message_id = $1 AND action = 'acknowledge' AND outcome = 'succeeded')",
        )
        .bind(msg.id)
        .fetch_one(&mut *tx)
        .await?;
        if already_acked {
            return Ok(Ok(ActionableMessageOutcome {
                message_id: msg.id,
                action,
                outcome: "idempotent".to_owned(),
                resulting_state: current_state.as_str().to_owned(),
                error_code: None,
                audit_operation_id: msg.audit_operation_id,
                local_cash_transaction_id: None,
            }));
        }
    }

    let Some(next_state) = validate_action_transition(current_state, action) else {
        return Ok(Err(MessageActionError::StateUnavailable));
    };

    let outcome = match action {
        MessageActionKind::Apply => {
            apply_message_tx(&mut tx, &msg, actor_id, context_id, initiator).await?
        }
        MessageActionKind::Acknowledge | MessageActionKind::Reject => {
            respond_message_tx(&mut tx, &msg, actor_id, context_id, action, next_state).await?
        }
        MessageActionKind::Revert => {
            revert_message_tx(&mut tx, &msg, actor_id, context_id).await?
        }
    };

    if outcome.outcome == "denied" {
        tx.commit().await?;
        return match outcome.error_code.as_deref() {
            Some("paid_history") => Ok(Err(MessageActionError::PaidHistoryLocked)),
            _ => Ok(Err(MessageActionError::InvalidPayload)),
        };
    }

    tx.commit().await?;
    Ok(Ok(outcome))
}

async fn record_denied_apply_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    actor_id: i64,
    context_id: i64,
    initiator: &str,
    error_code: &str,
) -> Result<ActionableMessageOutcome, DbError> {
    record_message_action_tx(
        tx,
        msg,
        actor_id,
        context_id,
        MessageActionKind::Apply,
        initiator,
        "denied",
        MessageActionState::Pending,
        Some(error_code),
        None,
    )
    .await?;
    Ok(ActionableMessageOutcome {
        message_id: msg.id,
        action: MessageActionKind::Apply,
        outcome: "denied".to_owned(),
        resulting_state: "pending".to_owned(),
        error_code: Some(error_code.to_owned()),
        audit_operation_id: None,
        local_cash_transaction_id: None,
    })
}

async fn apply_message_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    actor_id: i64,
    context_id: i64,
    initiator: &str,
) -> Result<ActionableMessageOutcome, DbError> {
    let Some(parsed) = msg.headers.as_deref().and_then(parse_actionable_headers) else {
        return record_denied_apply_tx(tx, msg, actor_id, context_id, initiator, "invalid_payload").await;
    };

    let op = begin_audit_operation_tx(
        tx,
        BeginAuditOperationInput {
            actor_id: Some(actor_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::ActionableMessage,
            parent_operation_id: msg.audit_operation_id,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({ "message_id": msg.id, "action": parsed.action, "initiator": initiator }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    let local_id = if parsed.action == "destroy" {
        destroy_counterpart_tx(tx, msg, actor_id, context_id, op.id).await?
    } else {
        upsert_counterpart_tx(tx, msg, &parsed.payload, actor_id, context_id, op.id).await?
    };

    let Some(local_cash_id) = local_id else {
        return record_denied_apply_tx(tx, msg, actor_id, context_id, initiator, "paid_history").await;
    };

    let is_auto = initiator == "automatic";
    sqlx::query(
        "UPDATE messages SET action_state = 'accepted', applied_at = NOW(), \
         audit_operation_id = $1, auto_applied = $2, updated_at = NOW() WHERE id = $3",
    )
    .bind(op.id)
    .bind(is_auto)
    .bind(msg.id)
    .execute(&mut **tx)
    .await?;

    record_message_action_tx(
        tx,
        msg,
        actor_id,
        context_id,
        MessageActionKind::Apply,
        initiator,
        "succeeded",
        MessageActionState::Accepted,
        None,
        Some(op.id),
    )
    .await?;

    recalculate_context_balances_tx(tx, context_id).await?;

    Ok(ActionableMessageOutcome {
        message_id: msg.id,
        action: MessageActionKind::Apply,
        outcome: "succeeded".to_owned(),
        resulting_state: "accepted".to_owned(),
        error_code: None,
        audit_operation_id: Some(op.id),
        local_cash_transaction_id: if parsed.action == "destroy" {
            None
        } else {
            Some(local_cash_id)
        },
    })
}

async fn ensure_non_payer_friend_entity_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    friendship_id: Option<i64>,
    actor_id: i64,
    cash_tx_id: i64,
) -> Result<Option<i64>, DbError> {
    let Some(fid) = friendship_id else {
        return Ok(None);
    };
    let Some(entity_id) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM entities WHERE user_id = $1 AND friendship_id = $2 LIMIT 1",
    )
    .bind(actor_id)
    .bind(fid)
    .fetch_optional(&mut **tx)
    .await?
    else {
        return Ok(None);
    };

    let existing_et: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM entity_transactions \
         WHERE entity_id = $1 AND transactable_type = 'CashTransaction' AND transactable_id = $2 LIMIT 1",
    )
    .bind(entity_id)
    .bind(cash_tx_id)
    .fetch_optional(&mut **tx)
    .await?;

    if existing_et.is_none() {
        sqlx::query(
            "INSERT INTO entity_transactions \
                (is_payer, status, price, price_to_be_returned, exchanges_count, entity_id, \
                 transactable_type, transactable_id, loan_return_percentage, created_at, updated_at) \
             VALUES (false, 'finished', 0, 0, 0, $1, 'CashTransaction', $2, 0.0, NOW(), NOW())",
        )
        .bind(entity_id)
        .bind(cash_tx_id)
        .execute(&mut **tx)
        .await?;
    }

    Ok(Some(entity_id))
}

#[allow(clippy::too_many_arguments)]
async fn apply_target_structure_update_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    target_cash_id: i64,
    description: &str,
    installments: &[ReplayInstallment],
    actor_id: i64,
    context_id: i64,
    op_id: Uuid,
) -> Result<Option<i64>, DbError> {
    let tx_row: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT cash_transaction_type FROM cash_transactions \
         WHERE id = $1 AND user_id = $2 AND context_id = $3 LIMIT 1",
    )
    .bind(target_cash_id)
    .bind(actor_id)
    .bind(context_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((tx_type,)) = tx_row else {
        return Ok(None);
    };

    let price_i32 =
        i32::try_from(installments.iter().map(|i| i64::from(i.price)).sum::<i64>()).unwrap_or(0);
    let inst_count = i32::try_from(installments.len().max(1)).unwrap_or(1);
    let first_ts = installments.first().map_or_else(
        || {
            NaiveDate::from_ymd_opt(2027, 1, 1)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap()
        },
        |i| i.date,
    );
    let all_paid = !installments.is_empty() && installments.iter().all(|i| i.paid.unwrap_or(false));

    sqlx::query(
        "UPDATE cash_transactions SET description = $1, date = $2, month = $3, year = $4, \
         price = $5, starting_price = $5, paid = $6, cash_installments_count = $7, updated_at = NOW() \
         WHERE id = $8",
    )
    .bind(description)
    .bind(first_ts)
    .bind(i32::try_from(first_ts.month()).unwrap_or(1))
    .bind(first_ts.year())
    .bind(price_i32)
    .bind(all_paid)
    .bind(inst_count)
    .bind(target_cash_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
    )
    .bind(target_cash_id)
    .execute(&mut **tx)
    .await?;

    insert_counterpart_installments_and_audit_tx(
        tx,
        target_cash_id,
        installments,
        inst_count,
        true,
        description,
        price_i32,
        actor_id,
        context_id,
        msg.id,
        op_id,
        false,
    )
    .await?;

    if tx_type.as_deref() == Some("Exchange") {
        sync_exchange_projection_back_to_source_tx(tx, target_cash_id).await?;
    }

    sync_cash_tx_rollups_tx(tx, actor_id, target_cash_id, &[], &[], &[]).await?;

    Ok(Some(target_cash_id))
}

#[allow(clippy::too_many_lines)]
async fn upsert_counterpart_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    payload: &Value,
    actor_id: i64,
    context_id: i64,
    op_id: Uuid,
) -> Result<Option<i64>, DbError> {
    let replay = &payload["replay"];
    let description = replay["description"].as_str().unwrap_or("Shared exchange");
    let installments = parse_replay_installments(replay);

    if let Some(target_cash_id) = replay["target_cash_transaction_id"].as_i64() {
        return apply_target_structure_update_tx(
            tx,
            msg,
            target_cash_id,
            description,
            &installments,
            actor_id,
            context_id,
            op_id,
        )
        .await;
    }

    let is_cash_loan = msg.reference_transactable_type.as_deref() == Some("CashTransaction")
        && replay["intent"].as_str() == Some("loan");

    if is_cash_loan {
        let cash_id = upsert_counterpart_loan_graph_tx(
            tx,
            msg,
            replay,
            description,
            &installments,
            actor_id,
            context_id,
            op_id,
        )
        .await?;
        return Ok(Some(cash_id));
    }

    let price_i32 = i32::try_from(replay["price"].as_i64().unwrap_or(0)).unwrap_or(0);
    let first_ts = installments.first().map_or_else(
        || {
            NaiveDate::from_ymd_opt(2027, 1, 1)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap()
        },
        |i| i.date,
    );
    let inst_count = i32::try_from(installments.len().max(1)).unwrap_or(1);
    let (cash_id, was_existing, swapped_old_cats) = upsert_counterpart_cash_header_tx(
        tx,
        msg,
        actor_id,
        context_id,
        description,
        first_ts,
        price_i32,
        inst_count,
        false,
        None,
        "BORROW RETURN",
    )
    .await?;

    if was_existing {
        let child_return_ids: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM cash_transactions \
             WHERE user_id = $1 AND context_id = $2 \
               AND reference_transactable_type = 'CashTransaction' \
               AND reference_transactable_id = $3 \
               AND cash_transaction_type = 'Exchange'",
        )
        .bind(actor_id)
        .bind(context_id)
        .bind(cash_id)
        .fetch_all(&mut **tx)
        .await?;

        for child_id in &child_return_ids {
            let child_paid: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM installments \
                 WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 \
                   AND COALESCE(paid, false) = true)",
            )
            .bind(child_id)
            .fetch_one(&mut **tx)
            .await?;
            if child_paid {
                return Ok(None);
            }
        }

        if !child_return_ids.is_empty() {
            sqlx::query(
                "DELETE FROM exchanges WHERE entity_transaction_id IN \
                 (SELECT id FROM entity_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1)",
            )
            .bind(cash_id)
            .execute(&mut **tx)
            .await?;
            sqlx::query(
                "DELETE FROM exchanges WHERE cash_transaction_id = ANY($1)",
            )
            .bind(&child_return_ids)
            .execute(&mut **tx)
            .await?;
            sqlx::query(
                "UPDATE entity_transactions SET is_payer = false, status = 'finished', \
                 price = 0, price_to_be_returned = 0, exchanges_count = 0, updated_at = NOW() \
                 WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
            )
            .bind(cash_id)
            .execute(&mut **tx)
            .await?;
        }

        for child_id in child_return_ids {
            delete_cash_tx_bundle_tx(tx, child_id, actor_id, context_id, op_id).await?;
        }
    }

    insert_counterpart_installments_and_audit_tx(
        tx,
        cash_id,
        &installments,
        inst_count,
        was_existing,
        description,
        price_i32,
        actor_id,
        context_id,
        msg.id,
        op_id,
        false,
    )
    .await?;

    let _ = ensure_non_payer_friend_entity_tx(tx, msg.friendship_id, actor_id, cash_id).await?;
    sync_cash_tx_rollups_tx(tx, actor_id, cash_id, &swapped_old_cats, &[], &[]).await?;

    Ok(Some(cash_id))
}

#[allow(clippy::too_many_arguments)]
async fn upsert_counterpart_loan_graph_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    replay: &Value,
    description: &str,
    return_exchanges: &[ReplayInstallment],
    actor_id: i64,
    context_id: i64,
    op_id: Uuid,
) -> Result<i64, DbError> {
    let loan_price_i32 = i32::try_from(
        replay["loan_price"]
            .as_i64()
            .or_else(|| replay["price"].as_i64())
            .unwrap_or(0),
    )
    .unwrap_or(0);
    let parent_ts = replay["parent_date"]
        .as_str()
        .or_else(|| replay["date"].as_str())
        .and_then(parse_replay_datetime)
        .or_else(|| return_exchanges.first().map(|i| i.date))
        .unwrap_or_else(|| {
            NaiveDate::from_ymd_opt(2027, 1, 1)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap()
        });
    let parent_paid = replay["parent_paid"].as_bool().unwrap_or(false);

    let (loan_cash_id, was_existing, swapped_old_cats) = upsert_counterpart_cash_header_tx(
        tx,
        msg,
        actor_id,
        context_id,
        description,
        parent_ts,
        loan_price_i32,
        1,
        parent_paid,
        None,
        "EXCHANGE",
    )
    .await?;

    let loan_installments = vec![ReplayInstallment {
        number: 1,
        date: parent_ts,
        month: i32::try_from(parent_ts.month()).unwrap_or(1),
        year: parent_ts.year(),
        price: loan_price_i32,
        paid: Some(parent_paid),
    }];
    insert_counterpart_installments_and_audit_tx(
        tx,
        loan_cash_id,
        &loan_installments,
        1,
        was_existing,
        description,
        loan_price_i32,
        actor_id,
        context_id,
        msg.id,
        op_id,
        parent_paid,
    )
    .await?;

    if !return_exchanges.is_empty() {
        upsert_counterpart_loan_return_tx(
            tx,
            msg,
            loan_cash_id,
            description,
            return_exchanges,
            actor_id,
            context_id,
            op_id,
        )
        .await?;
    }

    sync_cash_tx_rollups_tx(tx, actor_id, loan_cash_id, &swapped_old_cats, &[], &[]).await?;

    Ok(loan_cash_id)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn upsert_counterpart_loan_return_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    loan_cash_id: i64,
    description: &str,
    return_exchanges: &[ReplayInstallment],
    actor_id: i64,
    context_id: i64,
    op_id: Uuid,
) -> Result<(), DbError> {
    let return_total_i32 =
        i32::try_from(return_exchanges.iter().map(|i| i64::from(i.price)).sum::<i64>())
            .unwrap_or(0);
    let return_first_ts = return_exchanges[0].date;
    let return_count = i32::try_from(return_exchanges.len()).unwrap_or(1);

    let direct_return_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 \
           AND reference_transactable_type = 'CashTransaction' \
           AND reference_transactable_id = $3 \
           AND cash_transaction_type = 'Exchange' \
         LIMIT 1",
    )
    .bind(actor_id)
    .bind(context_id)
    .bind(loan_cash_id)
    .fetch_optional(&mut **tx)
    .await?;

    let existing_return_id = if direct_return_id.is_some() {
        direct_return_id
    } else {
        sqlx::query_scalar(
            "SELECT ct.id FROM cash_transactions ct \
             INNER JOIN exchanges ex ON ex.cash_transaction_id = ct.id \
             INNER JOIN entity_transactions et ON et.id = ex.entity_transaction_id \
             WHERE ct.user_id = $1 AND ct.context_id = $2 \
               AND ct.cash_transaction_type = 'Exchange' \
               AND et.transactable_type = 'CashTransaction' \
               AND et.transactable_id = $3 \
             ORDER BY ct.id ASC LIMIT 1",
        )
        .bind(actor_id)
        .bind(context_id)
        .bind(loan_cash_id)
        .fetch_optional(&mut **tx)
        .await?
    };

    let loan_bank_account_id: Option<i64> = sqlx::query_scalar(
        "SELECT user_bank_account_id FROM cash_transactions WHERE id = $1 LIMIT 1",
    )
    .bind(loan_cash_id)
    .fetch_optional(&mut **tx)
    .await?
    .flatten();

    let mut existing_paid_by_number: std::collections::HashMap<i32, bool> =
        std::collections::HashMap::new();
    let return_cash_id = if let Some(rid) = existing_return_id {
        let paid_rows: Vec<(i32, bool)> = sqlx::query_as(
            "SELECT number, COALESCE(paid, false) FROM installments \
             WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
        )
        .bind(rid)
        .fetch_all(&mut **tx)
        .await?;
        existing_paid_by_number = paid_rows.into_iter().collect();

        sqlx::query(
            "UPDATE cash_transactions SET description = $1, date = $2, month = $3, year = $4, \
             price = $5, starting_price = $5, cash_installments_count = $6, \
             user_bank_account_id = COALESCE(user_bank_account_id, $7), updated_at = NOW() \
             WHERE id = $8",
        )
        .bind(description)
        .bind(return_first_ts)
        .bind(i32::try_from(return_first_ts.month()).unwrap_or(1))
        .bind(return_first_ts.year())
        .bind(return_total_i32)
        .bind(return_count)
        .bind(loan_bank_account_id)
        .bind(rid)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
        )
        .bind(rid)
        .execute(&mut **tx)
        .await?;
        rid
    } else {
        let new_rid: i64 = sqlx::query_scalar(
            "INSERT INTO cash_transactions \
                (user_id, context_id, user_bank_account_id, description, date, month, year, starting_price, price, \
                 paid, imported, cash_transaction_type, cash_installments_count, \
                 reference_transactable_type, reference_transactable_id, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, false, false, 'Exchange', $9, 'CashTransaction', $10, NOW(), NOW()) \
             RETURNING id",
        )
        .bind(actor_id)
        .bind(context_id)
        .bind(loan_bank_account_id)
        .bind(description)
        .bind(return_first_ts)
        .bind(i32::try_from(return_first_ts.month()).unwrap_or(1))
        .bind(return_first_ts.year())
        .bind(return_total_i32)
        .bind(return_count)
        .bind(loan_cash_id)
        .fetch_one(&mut **tx)
        .await?;

        let ret_cat_id = ensure_named_category_tx(tx, actor_id, "EXCHANGE RETURN").await?;
        sqlx::query(
            "INSERT INTO category_transactions \
                (category_id, transactable_type, transactable_id, created_at, updated_at) \
             VALUES ($1, 'CashTransaction', $2, NOW(), NOW())",
        )
        .bind(ret_cat_id)
        .bind(new_rid)
        .execute(&mut **tx)
        .await?;
        new_rid
    };

    let merged_exchanges: Vec<ReplayInstallment> = return_exchanges
        .iter()
        .map(|ex| ReplayInstallment {
            number: ex.number,
            date: ex.date,
            month: ex.month,
            year: ex.year,
            price: ex.price,
            paid: ex
                .paid
                .or_else(|| existing_paid_by_number.get(&ex.number).copied()),
        })
        .collect();
    let all_return_paid =
        !merged_exchanges.is_empty() && merged_exchanges.iter().all(|i| i.paid.unwrap_or(false));

    sqlx::query("UPDATE cash_transactions SET paid = $1, updated_at = NOW() WHERE id = $2")
        .bind(all_return_paid)
        .bind(return_cash_id)
        .execute(&mut **tx)
        .await?;

    insert_counterpart_installments_and_audit_tx(
        tx,
        return_cash_id,
        &merged_exchanges,
        return_count,
        existing_return_id.is_some(),
        description,
        return_total_i32,
        actor_id,
        context_id,
        msg.id,
        op_id,
        false,
    )
    .await?;

    if let Some(friendship_id) = msg.friendship_id {
        let friend_entity_id: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM entities WHERE user_id = $1 AND friendship_id = $2 LIMIT 1",
        )
        .bind(actor_id)
        .bind(friendship_id)
        .fetch_optional(&mut **tx)
        .await?;
        if let Some(entity_id) = friend_entity_id {
            let existing_et: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM entity_transactions \
                 WHERE entity_id = $1 AND transactable_type = 'CashTransaction' AND transactable_id = $2 LIMIT 1",
            )
            .bind(entity_id)
            .bind(loan_cash_id)
            .fetch_optional(&mut **tx)
            .await?;

            let et_status = if all_return_paid { "finished" } else { "pending" };
            let et_id = if let Some(eid) = existing_et {
                sqlx::query(
                    "UPDATE entity_transactions SET is_payer = true, status = $1, \
                     price = $2, price_to_be_returned = $2, exchanges_count = $3, \
                     loan_return_percentage = 100.0, updated_at = NOW() WHERE id = $4",
                )
                .bind(et_status)
                .bind(return_total_i32)
                .bind(return_count)
                .bind(eid)
                .execute(&mut **tx)
                .await?;
                sqlx::query("DELETE FROM exchanges WHERE entity_transaction_id = $1")
                    .bind(eid)
                    .execute(&mut **tx)
                    .await?;
                eid
            } else {
                sqlx::query_scalar(
                    "INSERT INTO entity_transactions \
                        (is_payer, status, price, price_to_be_returned, exchanges_count, entity_id, \
                         transactable_type, transactable_id, loan_return_percentage, created_at, updated_at) \
                     VALUES (true, $1, $2, $2, $3, $4, 'CashTransaction', $5, 100.0, NOW(), NOW()) \
                     RETURNING id",
                )
                .bind(et_status)
                .bind(return_total_i32)
                .bind(return_count)
                .bind(entity_id)
                .bind(loan_cash_id)
                .fetch_one(&mut **tx)
                .await?
            };

            for ex in return_exchanges {
                sqlx::query(
                    "INSERT INTO exchanges \
                        (bound_type, exchange_type, number, starting_price, price, exchanges_count, \
                         entity_transaction_id, cash_transaction_id, date, month, year, created_at, updated_at) \
                     VALUES ('standalone', 'monetary', $1, $2, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW())",
                )
                .bind(ex.number)
                .bind(ex.price)
                .bind(return_count)
                .bind(et_id)
                .bind(return_cash_id)
                .bind(ex.date)
                .bind(ex.month)
                .bind(ex.year)
                .execute(&mut **tx)
                .await?;
            }

            let _ =
                ensure_non_payer_friend_entity_tx(tx, Some(friendship_id), actor_id, return_cash_id)
                    .await?;
        }
    }

    sync_cash_tx_rollups_tx(tx, actor_id, return_cash_id, &[], &[], &[]).await?;

    Ok(())
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn upsert_counterpart_cash_header_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    actor_id: i64,
    context_id: i64,
    description: &str,
    first_ts: NaiveDateTime,
    price_i32: i32,
    inst_count: i32,
    paid: bool,
    cash_transaction_type: Option<&str>,
    expected_category: &str,
) -> Result<(i64, bool, Vec<i64>), DbError> {

    let direct_existing_id: Option<i64> = if let (Some(rt), Some(rid)) = (
        msg.reference_transactable_type.as_deref(),
        msg.reference_transactable_id,
    ) {
        sqlx::query_scalar(
            "SELECT id FROM cash_transactions \
             WHERE user_id = $1 AND context_id = $2 \
               AND reference_transactable_type = $3 AND reference_transactable_id = $4 LIMIT 1",
        )
        .bind(actor_id)
        .bind(context_id)
        .bind(rt)
        .bind(rid)
        .fetch_optional(&mut **tx)
        .await?
    } else {
        None
    };

    let existing_id = if direct_existing_id.is_some() {
        direct_existing_id
    } else if msg.reference_transactable_type.as_deref() == Some("CashTransaction")
        && let Some(rid) = msg.reference_transactable_id
    {
        sqlx::query_scalar(
            "SELECT target.id FROM cash_transactions sender_tx \
             INNER JOIN cash_transactions target ON target.id = sender_tx.reference_transactable_id \
             WHERE sender_tx.id = $1 \
               AND sender_tx.reference_transactable_type = 'CashTransaction' \
               AND target.user_id = $2 AND target.context_id = $3 \
             LIMIT 1",
        )
        .bind(rid)
        .bind(actor_id)
        .bind(context_id)
        .fetch_optional(&mut **tx)
        .await?
    } else {
        None
    };

    if let Some(cid) = existing_id {
        sqlx::query(
            "UPDATE cash_transactions SET description = $1, date = $2, month = $3, year = $4, \
             price = $5, starting_price = $5, paid = $6, cash_installments_count = $7, \
             cash_transaction_type = COALESCE($8, cash_transaction_type), updated_at = NOW() \
             WHERE id = $9",
        )
        .bind(description)
        .bind(first_ts)
        .bind(i32::try_from(first_ts.month()).unwrap_or(1))
        .bind(first_ts.year())
        .bind(price_i32)
        .bind(paid)
        .bind(inst_count)
        .bind(cash_transaction_type)
        .bind(cid)
        .execute(&mut **tx)
        .await?;

        sqlx::query(
            "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
        )
        .bind(cid)
        .execute(&mut **tx)
        .await?;

        let opposite_category = if expected_category.eq_ignore_ascii_case("BORROW RETURN") {
            "EXCHANGE"
        } else {
            "BORROW RETURN"
        };
        let old_cat_ids: Vec<i64> = sqlx::query_scalar(
            "SELECT ct.category_id FROM category_transactions ct \
             INNER JOIN categories c ON c.id = ct.category_id \
             WHERE ct.transactable_type = 'CashTransaction' AND ct.transactable_id = $1 \
               AND UPPER(c.category_name) = $2",
        )
        .bind(cid)
        .bind(opposite_category)
        .fetch_all(&mut **tx)
        .await?;
        if !old_cat_ids.is_empty() {
            sqlx::query(
                "DELETE FROM category_transactions \
                 WHERE transactable_type = 'CashTransaction' AND transactable_id = $1 \
                   AND category_id = ANY($2)",
            )
            .bind(cid)
            .bind(&old_cat_ids)
            .execute(&mut **tx)
            .await?;
            let target_cat_id = if expected_category.eq_ignore_ascii_case("BORROW RETURN") {
                ensure_borrow_return_category_tx(tx, actor_id).await?
            } else {
                ensure_exchange_category_tx(tx, actor_id).await?
            };
            sqlx::query(
                "INSERT INTO category_transactions \
                    (category_id, transactable_type, transactable_id, created_at, updated_at) \
                 VALUES ($1, 'CashTransaction', $2, NOW(), NOW()) \
                 ON CONFLICT DO NOTHING",
            )
            .bind(target_cat_id)
            .bind(cid)
            .execute(&mut **tx)
            .await?;
        }
        return Ok((cid, true, old_cat_ids));
    }

    let default_bank_account_id: Option<i64> = sqlx::query_scalar(
        "SELECT default_cash_transaction_user_bank_account_id::bigint \
         FROM user_preferences WHERE user_id = $1 LIMIT 1",
    )
    .bind(actor_id)
    .fetch_optional(&mut **tx)
    .await?
    .flatten();

    let new_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
            (user_id, context_id, user_bank_account_id, description, date, month, year, starting_price, price, \
             paid, imported, cash_transaction_type, cash_installments_count, reference_transactable_type, \
             reference_transactable_id, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9, false, $10, $11, $12, $13, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(actor_id)
    .bind(context_id)
    .bind(default_bank_account_id)
    .bind(description)
    .bind(first_ts)
    .bind(i32::try_from(first_ts.month()).unwrap_or(1))
    .bind(first_ts.year())
    .bind(price_i32)
    .bind(paid)
    .bind(cash_transaction_type)
    .bind(inst_count)
    .bind(msg.reference_transactable_type.as_deref())
    .bind(msg.reference_transactable_id)
    .fetch_one(&mut **tx)
    .await?;

    let cat_id = if expected_category.eq_ignore_ascii_case("BORROW RETURN") {
        ensure_borrow_return_category_tx(tx, actor_id).await?
    } else {
        ensure_exchange_category_tx(tx, actor_id).await?
    };
    sqlx::query(
        "INSERT INTO category_transactions \
            (category_id, transactable_type, transactable_id, created_at, updated_at) \
         VALUES ($1, 'CashTransaction', $2, NOW(), NOW())",
    )
    .bind(cat_id)
    .bind(new_id)
    .execute(&mut **tx)
    .await?;
    Ok((new_id, false, Vec::new()))
}

#[allow(clippy::too_many_arguments)]
async fn insert_counterpart_installments_and_audit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_id: i64,
    installments: &[ReplayInstallment],
    inst_count: i32,
    was_existing: bool,
    description: &str,
    price_i32: i32,
    actor_id: i64,
    context_id: i64,
    message_id: i64,
    op_id: Uuid,
    default_paid: bool,
) -> Result<(), DbError> {
    for inst in installments {
        let inst_paid = inst.paid.unwrap_or(default_paid);
        sqlx::query(
            "INSERT INTO installments \
                (installment_type, cash_transaction_id, number, date, month, year, \
                 starting_price, price, paid, cash_installments_count, created_at, updated_at) \
             VALUES ('CashInstallment', $1, $2, $3, $4, $5, $6, $6, $7, $8, NOW(), NOW())",
        )
        .bind(cash_id)
        .bind(inst.number)
        .bind(inst.date)
        .bind(inst.month)
        .bind(inst.year)
        .bind(inst.price)
        .bind(inst_paid)
        .bind(inst_count)
        .execute(&mut **tx)
        .await?;
    }

    record_audit_version_tx(
        tx,
        RecordAuditVersionInput {
            item_type: "CashTransaction".to_owned(),
            item_subtype: None,
            item_id: cash_id,
            event: if was_existing {
                AuditEventKind::Update
            } else {
                AuditEventKind::Create
            },
            whodunnit: Some(actor_id.to_string()),
            object: Some(json!({ "id": cash_id, "description": description, "price": price_i32 })),
            object_changes: None,
            operation_id: op_id,
            owner_id: actor_id,
            context_id: Some(context_id),
            mutation_source: MutationSource::ActionableMessage,
            metadata: json!({ "message_id": message_id }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit snapshot overflow",
    })?;

    Ok(())
}

async fn destroy_counterpart_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    actor_id: i64,
    context_id: i64,
    op_id: Uuid,
) -> Result<Option<i64>, DbError> {
    let direct_cash_id = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 \
           AND reference_transactable_type = $3 AND reference_transactable_id = $4 LIMIT 1",
    )
    .bind(actor_id)
    .bind(context_id)
    .bind(msg.reference_transactable_type.as_deref())
    .bind(msg.reference_transactable_id)
    .fetch_optional(&mut **tx)
    .await?;

    let cash_id = match direct_cash_id {
        Some(id) => Some(id),
        None if msg.reference_transactable_type.as_deref() == Some("CardTransaction") => {
            sqlx::query_scalar::<_, i64>(
                "SELECT ct.id FROM cash_transactions ct \
                 WHERE ct.user_id = $1 AND ct.context_id = $2 \
                   AND ct.reference_transactable_type = 'CashTransaction' \
                   AND ( \
                       ct.reference_transactable_id IN ( \
                           SELECT ex.cash_transaction_id FROM exchanges ex \
                           JOIN entity_transactions et ON et.id = ex.entity_transaction_id \
                           WHERE ex.cash_transaction_id IS NOT NULL \
                             AND ( \
                                 (et.transactable_type = 'CardTransaction' AND et.transactable_id = $3) \
                                 OR (et.transactable_type = 'LineItem' AND et.transactable_id IN ( \
                                     SELECT id FROM line_items WHERE transactable_type = 'CardTransaction' AND transactable_id = $3 \
                                 )) \
                             ) \
                       ) \
                       OR ct.reference_transactable_id IN ( \
                           SELECT id FROM cash_transactions \
                           WHERE reference_transactable_type = 'CardTransaction' AND reference_transactable_id = $3 \
                       ) \
                   ) \
                 ORDER BY ct.id ASC LIMIT 1",
            )
            .bind(actor_id)
            .bind(context_id)
            .bind(msg.reference_transactable_id)
            .fetch_optional(&mut **tx)
            .await?
        }
        None => None,
    };

    let Some(cash_id) = cash_id else {
        return Ok(Some(0));
    };

    let child_return_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 \
           AND reference_transactable_type = 'CashTransaction' \
           AND reference_transactable_id = $3 \
           AND cash_transaction_type = 'Exchange'",
    )
    .bind(actor_id)
    .bind(context_id)
    .bind(cash_id)
    .fetch_all(&mut **tx)
    .await?;

    for child_id in &child_return_ids {
        let child_paid: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM installments \
             WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 AND COALESCE(paid, false) = true)",
        )
        .bind(child_id)
        .fetch_one(&mut **tx)
        .await?;
        if child_paid {
            return Ok(None);
        }
    }

    let has_paid: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM installments \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 AND COALESCE(paid, false) = true)",
    )
    .bind(cash_id)
    .fetch_one(&mut **tx)
    .await?;
    if has_paid {
        return Ok(None);
    }

    for child_id in child_return_ids {
        delete_cash_tx_bundle_tx(tx, child_id, actor_id, context_id, op_id).await?;
    }
    delete_cash_tx_bundle_tx(tx, cash_id, actor_id, context_id, op_id).await?;
    Ok(Some(cash_id))
}

async fn respond_message_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    actor_id: i64,
    context_id: i64,
    action: MessageActionKind,
    next_state: MessageActionState,
) -> Result<ActionableMessageOutcome, DbError> {
    sqlx::query("UPDATE messages SET action_state = $1, updated_at = NOW() WHERE id = $2")
        .bind(next_state.as_str())
        .bind(msg.id)
        .execute(&mut **tx)
        .await?;

    record_message_action_tx(
        tx,
        msg,
        actor_id,
        context_id,
        action,
        "manual",
        "succeeded",
        next_state,
        None,
        None,
    )
    .await?;

    Ok(ActionableMessageOutcome {
        message_id: msg.id,
        action,
        outcome: "succeeded".to_owned(),
        resulting_state: next_state.as_str().to_owned(),
        error_code: None,
        audit_operation_id: None,
        local_cash_transaction_id: None,
    })
}

async fn revert_message_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    actor_id: i64,
    context_id: i64,
) -> Result<ActionableMessageOutcome, DbError> {
    let op = begin_audit_operation_tx(
        tx,
        BeginAuditOperationInput {
            actor_id: Some(actor_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::ActionableMessage,
            parent_operation_id: msg.audit_operation_id,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({ "message_id": msg.id, "action": "revert" }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    let destroyed = destroy_counterpart_tx(tx, msg, actor_id, context_id, op.id).await?;
    if destroyed.is_none() {
        record_message_action_tx(
            tx,
            msg,
            actor_id,
            context_id,
            MessageActionKind::Revert,
            "manual",
            "denied",
            MessageActionState::Accepted,
            Some("paid_history"),
            None,
        )
        .await?;
        return Ok(ActionableMessageOutcome {
            message_id: msg.id,
            action: MessageActionKind::Revert,
            outcome: "denied".to_owned(),
            resulting_state: "accepted".to_owned(),
            error_code: Some("paid_history".to_owned()),
            audit_operation_id: None,
            local_cash_transaction_id: None,
        });
    }

    sqlx::query(
        "UPDATE messages SET action_state = 'reverted', reverted_at = NOW(), updated_at = NOW() WHERE id = $1",
    )
    .bind(msg.id)
    .execute(&mut **tx)
    .await?;

    record_message_action_tx(
        tx,
        msg,
        actor_id,
        context_id,
        MessageActionKind::Revert,
        "manual",
        "succeeded",
        MessageActionState::Reverted,
        None,
        Some(op.id),
    )
    .await?;

    recalculate_context_balances_tx(tx, context_id).await?;

    Ok(ActionableMessageOutcome {
        message_id: msg.id,
        action: MessageActionKind::Revert,
        outcome: "succeeded".to_owned(),
        resulting_state: "reverted".to_owned(),
        error_code: None,
        audit_operation_id: Some(op.id),
        local_cash_transaction_id: None,
    })
}

async fn delete_cash_tx_bundle_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_id: i64,
    actor_id: i64,
    context_id: i64,
    op_id: Uuid,
) -> Result<(), DbError> {
    let (cats, ents) = collect_tx_allocation_ids_tx(tx, "CashTransaction", cash_id).await?;
    let bank_id: Option<i64> = sqlx::query_scalar(
        "SELECT user_bank_account_id FROM cash_transactions WHERE id = $1 LIMIT 1",
    )
    .bind(cash_id)
    .fetch_optional(&mut **tx)
    .await?
    .flatten();

    record_audit_version_tx(
        tx,
        RecordAuditVersionInput {
            item_type: "CashTransaction".to_owned(),
            item_subtype: None,
            item_id: cash_id,
            event: AuditEventKind::Destroy,
            whodunnit: Some(actor_id.to_string()),
            object: Some(json!({ "id": cash_id })),
            object_changes: None,
            operation_id: op_id,
            owner_id: actor_id,
            context_id: Some(context_id),
            mutation_source: MutationSource::ActionableMessage,
            metadata: json!({}),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit snapshot overflow",
    })?;

    sqlx::query(
        "DELETE FROM category_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(cash_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "DELETE FROM exchanges WHERE entity_transaction_id IN \
         (SELECT id FROM entity_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1)",
    )
    .bind(cash_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "DELETE FROM entity_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(cash_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
    )
    .bind(cash_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM cash_transactions WHERE id = $1")
        .bind(cash_id)
        .execute(&mut **tx)
        .await?;

    sync_category_and_entity_rollups_tx(tx, actor_id, &cats, &ents).await?;
    if let Some(bid) = bank_id {
        sync_user_bank_account_counters_tx(tx, bid).await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn record_message_action_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    actor_id: i64,
    context_id: i64,
    action: MessageActionKind,
    initiator: &str,
    outcome: &str,
    resulting_state: MessageActionState,
    error_code: Option<&str>,
    audit_operation_id: Option<Uuid>,
) -> Result<(), DbError> {
    let Some(friendship_id) = msg.friendship_id else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO message_actions \
            (message_id, conversation_id, friendship_id, actor_id, friend_id, recipient_context_id, \
             audit_operation_id, action, initiator, outcome, resulting_state, error_code, metadata, created_at) \
         VALUES \
            ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, '{}'::jsonb, NOW())",
    )
    .bind(msg.id)
    .bind(msg.conversation_id)
    .bind(friendship_id)
    .bind(actor_id)
    .bind(msg.user_id)
    .bind(context_id)
    .bind(audit_operation_id)
    .bind(action.as_str())
    .bind(initiator)
    .bind(outcome)
    .bind(resulting_state.as_str())
    .bind(error_code)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn resolve_recipient_context_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    friend_user_id: i64,
    scenario_key: Option<&str>,
) -> Result<Option<i64>, DbError> {
    if let Some(sk) = scenario_key {
        let sk_ctx = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM contexts WHERE user_id = $1 AND archived_at IS NULL \
             AND scenario_key::text = $2 LIMIT 1",
        )
        .bind(friend_user_id)
        .bind(sk)
        .fetch_optional(&mut **tx)
        .await?;
        if sk_ctx.is_some() {
            return Ok(sk_ctx);
        }
    }

    sqlx::query_scalar(
        "SELECT id FROM contexts WHERE user_id = $1 AND main = true AND archived_at IS NULL LIMIT 1",
    )
    .bind(friend_user_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn ensure_friend_conversation_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    sender_id: i64,
    friend_user_id: i64,
    friendship_id: i64,
    scenario_key: Option<&str>,
) -> Result<i64, DbError> {
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM conversations \
         WHERE kind = 'assistant' AND friendship_id = $1 \
           AND ($2::text IS NULL AND scenario_key IS NULL OR scenario_key = $2) \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(friendship_id)
    .bind(scenario_key)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(id) = existing {
        return Ok(id);
    }

    let conv_id: i64 = sqlx::query_scalar(
        "INSERT INTO conversations \
            (kind, friendship_id, scenario_key, last_message_at, created_at, updated_at) \
         VALUES ('assistant', $1, $2, NOW(), NOW(), NOW()) RETURNING id",
    )
    .bind(friendship_id)
    .bind(scenario_key)
    .fetch_one(&mut **tx)
    .await?;

    for uid in [sender_id, friend_user_id] {
        sqlx::query(
            "INSERT INTO conversation_participants (conversation_id, user_id, created_at, updated_at) \
             VALUES ($1, $2, NOW(), NOW())",
        )
        .bind(conv_id)
        .bind(uid)
        .execute(&mut **tx)
        .await?;
    }

    Ok(conv_id)
}

async fn fetch_actionable_msg_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    conv_id: i64,
    msg_id: i64,
) -> Result<ActionableMsgRow, DbError> {
    sqlx::query_as::<_, ActionableMsgRow>(
        "SELECT m.id, m.conversation_id, m.user_id, m.kind, m.action_state, m.headers, \
                m.reference_transactable_type, m.reference_transactable_id, m.audit_operation_id, \
                c.friendship_id, c.scenario_key \
         FROM messages m \
         JOIN conversations c ON c.id = m.conversation_id \
         WHERE m.conversation_id = $1 AND m.id = $2 LIMIT 1",
    )
    .bind(conv_id)
    .bind(msg_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn context_matches_scenario_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor_id: i64,
    context_id: i64,
    scenario_key: Option<&str>,
) -> Result<bool, DbError> {
    let row: Option<(bool, Option<String>)> = sqlx::query_as(
        "SELECT main, scenario_key::text FROM contexts WHERE id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind(context_id)
    .bind(actor_id)
    .fetch_optional(&mut **tx)
    .await?;

    let Some((is_main, ctx_sk)) = row else {
        return Ok(false);
    };
    if let Some(sk) = scenario_key {
        return Ok(ctx_sk.as_deref() == Some(sk));
    }
    Ok(is_main)
}

async fn ensure_exchange_category_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
) -> Result<i64, DbError> {
    ensure_named_category_tx(tx, user_id, "EXCHANGE").await
}

async fn ensure_borrow_return_category_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
) -> Result<i64, DbError> {
    ensure_named_category_tx(tx, user_id, "BORROW RETURN").await
}

async fn ensure_named_category_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    name: &str,
) -> Result<i64, DbError> {
    if let Some(id) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM categories WHERE user_id = $1 AND UPPER(category_name) = UPPER($2) LIMIT 1",
    )
    .bind(user_id)
    .bind(name)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(id);
    }
    sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, created_at, updated_at) \
         VALUES ($1, $2, true, true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(name)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

fn parse_replay_datetime(raw: &str) -> Option<NaiveDateTime> {
    let trimmed = raw.trim();
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.naive_utc());
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
        return Some(dt);
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M") {
        return Some(dt);
    }
    let date = NaiveDate::parse_from_str(trimmed.get(..10)?, "%Y-%m-%d").ok()?;
    date.and_hms_opt(12, 0, 0)
}

fn parse_replay_installments(replay: &Value) -> Vec<ReplayInstallment> {
    let Some(arr) = replay["exchanges"]
        .as_array()
        .or_else(|| replay["cash_installments_attributes"].as_array())
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let date_raw = item["date"].as_str()?;
            let date = parse_replay_datetime(date_raw)?;
            Some(ReplayInstallment {
                number: i32::try_from(item["number"].as_i64().unwrap_or(1)).unwrap_or(1),
                date,
                month: i32::try_from(item["month"].as_i64().unwrap_or(i64::from(date.month())))
                    .unwrap_or(1),
                year: i32::try_from(item["year"].as_i64().unwrap_or(i64::from(date.year())))
                    .unwrap_or(2027),
                price: i32::try_from(item["price"].as_i64().unwrap_or(0)).unwrap_or(0),
                paid: item["paid"].as_bool(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_replay_installments_cleanly() {
        let replay = json!({
            "exchanges": [
                { "number": 1, "date": "2027-02-15", "month": 2, "year": 2027, "price": -500 },
                { "number": 2, "date": "2027-03-15", "month": 3, "year": 2027, "price": -500 }
            ]
        });
        let items = parse_replay_installments(&replay);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].price, -500);
        assert_eq!(items[1].month, 3);
    }
}
