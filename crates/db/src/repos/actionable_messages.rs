use chrono::{Datelike, NaiveDate};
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
use crate::repos::cash_transactions::recalculate_context_balances_tx;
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
    date: NaiveDate,
    month: i32,
    year: i32,
    price: i32,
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
                "date": e.date.date().to_string(),
                "month": e.month,
                "year": e.year,
                "price": -e.price,
            })
        })
        .collect();
    let mirrored_total: i64 = params.exchanges.iter().map(|e| i64::from(-e.price)).sum();
    let first_date = params
        .exchanges
        .first()
        .map_or_else(|| "2027-01-01".to_owned(), |e| e.date.date().to_string());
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

    let Some(next_state) = validate_action_transition(current_state, action) else {
        return Ok(Err(MessageActionError::StateUnavailable));
    };

    let outcome = match action {
        MessageActionKind::Apply => {
            apply_message_tx(&mut tx, &msg, actor_id, context_id, "manual").await?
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
    let price_i32 = i32::try_from(replay["price"].as_i64().unwrap_or(0)).unwrap_or(0);
    let installments = parse_replay_installments(replay);
    let first_date = installments
        .first()
        .map_or_else(|| NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), |i| i.date);
    let inst_count = i32::try_from(installments.len().max(1)).unwrap_or(1);
    let (cash_id, was_existing) = upsert_counterpart_cash_header_tx(
        tx,
        msg,
        actor_id,
        context_id,
        description,
        first_date,
        price_i32,
        inst_count,
    )
    .await?;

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
    )
    .await?;

    Ok(Some(cash_id))
}

#[allow(clippy::too_many_arguments)]
async fn upsert_counterpart_cash_header_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    msg: &ActionableMsgRow,
    actor_id: i64,
    context_id: i64,
    description: &str,
    first_date: NaiveDate,
    price_i32: i32,
    inst_count: i32,
) -> Result<(i64, bool), DbError> {
    let first_ts = first_date
        .and_hms_opt(12, 0, 0)
        .unwrap_or_else(|| first_date.and_hms_opt(0, 0, 0).unwrap_or_default());

    let existing_id: Option<i64> = if let (Some(rt), Some(rid)) = (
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

    if let Some(cid) = existing_id {
        sqlx::query(
            "UPDATE cash_transactions SET description = $1, date = $2, month = $3, year = $4, \
             price = $5, starting_price = $5, cash_installments_count = $6, updated_at = NOW() \
             WHERE id = $7",
        )
        .bind(description)
        .bind(first_ts)
        .bind(i32::try_from(first_date.month()).unwrap_or(1))
        .bind(first_date.year())
        .bind(price_i32)
        .bind(inst_count)
        .bind(cid)
        .execute(&mut **tx)
        .await?;

        sqlx::query(
            "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
        )
        .bind(cid)
        .execute(&mut **tx)
        .await?;
        return Ok((cid, true));
    }

    let new_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
            (user_id, context_id, description, date, month, year, starting_price, price, \
             paid, imported, cash_installments_count, reference_transactable_type, \
             reference_transactable_id, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $7, false, false, $8, $9, $10, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(actor_id)
    .bind(context_id)
    .bind(description)
    .bind(first_ts)
    .bind(i32::try_from(first_date.month()).unwrap_or(1))
    .bind(first_date.year())
    .bind(price_i32)
    .bind(inst_count)
    .bind(msg.reference_transactable_type.as_deref())
    .bind(msg.reference_transactable_id)
    .fetch_one(&mut **tx)
    .await?;

    let cat_id = ensure_exchange_category_tx(tx, actor_id).await?;
    sqlx::query(
        "INSERT INTO category_transactions \
            (category_id, transactable_type, transactable_id, created_at, updated_at) \
         VALUES ($1, 'CashTransaction', $2, NOW(), NOW())",
    )
    .bind(cat_id)
    .bind(new_id)
    .execute(&mut **tx)
    .await?;
    Ok((new_id, false))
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
) -> Result<(), DbError> {
    for inst in installments {
        let ts = inst
            .date
            .and_hms_opt(12, 0, 0)
            .unwrap_or_else(|| inst.date.and_hms_opt(0, 0, 0).unwrap_or_default());
        sqlx::query(
            "INSERT INTO installments \
                (installment_type, cash_transaction_id, number, date, month, year, \
                 starting_price, price, paid, cash_installments_count, created_at, updated_at) \
             VALUES ('CashInstallment', $1, $2, $3, $4, $5, $6, $6, false, $7, NOW(), NOW())",
        )
        .bind(cash_id)
        .bind(inst.number)
        .bind(ts)
        .bind(inst.month)
        .bind(inst.year)
        .bind(inst.price)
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
    if let Some(id) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM categories WHERE user_id = $1 AND category_name = 'EXCHANGE' LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(id);
    }
    sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, created_at, updated_at) \
         VALUES ($1, 'EXCHANGE', true, true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

fn parse_replay_installments(replay: &Value) -> Vec<ReplayInstallment> {
    let Some(arr) = replay["exchanges"].as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let date = NaiveDate::parse_from_str(item["date"].as_str()?, "%Y-%m-%d").ok()?;
            Some(ReplayInstallment {
                number: i32::try_from(item["number"].as_i64().unwrap_or(1)).unwrap_or(1),
                date,
                month: i32::try_from(item["month"].as_i64().unwrap_or(i64::from(date.month())))
                    .unwrap_or(1),
                year: i32::try_from(item["year"].as_i64().unwrap_or(i64::from(date.year())))
                    .unwrap_or(2027),
                price: i32::try_from(item["price"].as_i64().unwrap_or(0)).unwrap_or(0),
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
