use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
use finance_domain::{
    AuditEventKind, AuditSource, CardKind, Cents, EntityTxStatus, ExchangeBoundType, ExchangeType,
    MutationSource, brasilia_naive_to_utc_naive, compute_loan_return_percentage,
    format_card_bound_projection_description,
};
use serde_json::json;
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::actionable_messages::{FriendNotificationParams, emit_friend_exchange_notification_tx};
use crate::repos::audits::{
    BeginAuditOperationInput, RecordAuditVersionInput, begin_audit_operation_tx,
    record_audit_version_tx,
};
use crate::repos::card_transactions::cash_transaction_has_paid_history_tx;
use crate::repos::cash_transactions::{
    collect_tx_allocation_ids_tx, recalculate_context_balances_tx, sync_cash_tx_rollups_tx,
    sync_category_and_entity_rollups_tx, sync_user_bank_account_counters_tx,
};
use crate::types::cents_to_pg;

#[derive(Debug, Clone, FromRow)]
pub struct EntityTransactionRecord {
    pub id: i64,
    pub entity_id: i64,
    pub transactable_type: String,
    pub transactable_id: i64,
    pub is_payer: bool,
    pub status: String,
    pub price: i32,
    pub price_to_be_returned: i32,
    pub exchanges_count: i32,
    pub loan_return_percentage: f64,
}

#[derive(Debug, Clone, FromRow)]
pub struct ExchangeRecord {
    pub id: i64,
    pub entity_transaction_id: i64,
    pub cash_transaction_id: Option<i64>,
    pub cash_transaction_paid: Option<bool>,
    pub bound_type: String,
    pub exchange_type: String,
    pub number: i32,
    pub starting_price: i32,
    pub price: i32,
    pub exchanges_count: i32,
    pub date: NaiveDateTime,
    pub month: i32,
    pub year: i32,
}

#[derive(Debug, Clone)]
pub struct ExchangeItemInput {
    pub bound_type: ExchangeBoundType,
    pub exchange_type: ExchangeType,
    pub price: Cents,
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    pub month: Option<i32>,
    pub year: Option<i32>,
}

#[derive(Debug, Clone)]
pub struct UpsertEntityTransactionInput {
    pub transactable_type: String,
    pub transactable_id: i64,
    pub entity_id: i64,
    pub price: Cents,
    pub price_to_be_returned: Cents,
    pub exchanges: Vec<ExchangeItemInput>,
    pub historical_correction_confirmation: bool,
    pub friend_notification_intent: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EntityTransactionWithExchanges {
    pub entity_transaction: EntityTransactionRecord,
    pub exchanges: Vec<ExchangeRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeError {
    InvalidTransactableType,
    TransactableNotFound,
    EntityNotFound,
    InvalidPrice,
    CardBoundRequiresCreditCard,
    PaidProjectionLocked,
    EntityTransactionNotFound,
    DiscountEntityForbidden,
    ExchangeScheduleMismatch,
}

struct ParentInfo {
    description: String,
    price: i32,
    date: Option<NaiveDateTime>,
    paid: bool,
    user_bank_account_id: Option<i64>,
    user_card_id: Option<i64>,
    card_kind: Option<CardKind>,
    card_name: Option<String>,
    card_due_date_day: Option<i32>,
    line_item_kind: Option<String>,
    friend_notification_intent: Option<String>,
}

fn clamped_due_date(year: i32, month: i32, due_day: i32) -> NaiveDate {
    let month_u32 = u32::try_from(month.clamp(1, 12)).unwrap_or(1);
    let day_u32 = u32::try_from(due_day.clamp(1, 31)).unwrap_or(1);
    for d in (1..=day_u32).rev() {
        if let Some(date) = NaiveDate::from_ymd_opt(year, month_u32, d) {
            return date;
        }
    }
    NaiveDate::from_ymd_opt(year, month_u32, 1).expect("valid first of month")
}

pub async fn list_entity_transactions_for_tx(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    transactable_type: &str,
    transactable_id: i64,
) -> Result<Result<Vec<EntityTransactionWithExchanges>, ExchangeError>, DbError> {
    let mut conn = pool.acquire().await?;
    if load_parent_info_conn(&mut conn, user_id, context_id, transactable_type, transactable_id)
        .await?
        .is_none()
    {
        return Ok(Err(ExchangeError::TransactableNotFound));
    }

    let rows = sqlx::query_as::<_, EntityTransactionRecord>(
        "SELECT id, entity_id, transactable_type, transactable_id, is_payer, status, \
                price, price_to_be_returned, exchanges_count, loan_return_percentage::float8 \
         FROM entity_transactions \
         WHERE transactable_type = $1 AND transactable_id = $2 \
         ORDER BY id ASC",
    )
    .bind(transactable_type)
    .bind(transactable_id)
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for et in rows {
        let exchanges = fetch_exchanges_for_et(pool, et.id).await?;
        out.push(EntityTransactionWithExchanges {
            entity_transaction: et,
            exchanges,
        });
    }
    Ok(Ok(out))
}

pub async fn upsert_entity_transaction(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: UpsertEntityTransactionInput,
) -> Result<Result<EntityTransactionWithExchanges, ExchangeError>, DbError> {
    let mut tx = pool.begin().await?;
    let op_id = begin_audit_operation_tx(
        &mut tx,
        BeginAuditOperationInput {
            actor_id: Some(user_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::Api,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({
                "action": "upsert_entity_transaction",
                "transactable_type": input.transactable_type,
                "transactable_id": input.transactable_id,
            }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?
    .id;

    let res = match upsert_entity_transaction_in_tx(&mut tx, user_id, context_id, op_id, input).await? {
        Ok(v) => v,
        Err(err) => return Ok(Err(err)),
    };

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;
    Ok(Ok(res))
}

pub(crate) async fn upsert_entity_transaction_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    op_id: Uuid,
    input: UpsertEntityTransactionInput,
) -> Result<Result<EntityTransactionWithExchanges, ExchangeError>, DbError> {
    let (parent, entity_name, et_price_i32, return_price_i32) =
        match validate_upsert_input_conn(tx, user_id, context_id, &input).await? {
            Ok(v) => v,
            Err(err) => return Ok(Err(err)),
        };

    let (existing_et, old_cash_ids) = match prepare_existing_et_tx(tx, &input).await? {
        Ok(res) => res,
        Err(err) => return Ok(Err(err)),
    };

    let was_update = existing_et
        .as_ref()
        .is_some_and(|et| et.exchanges_count > 0 || et.price_to_be_returned != 0);
    let et_record = upsert_entity_transaction_row_tx(
        tx,
        existing_et,
        &input,
        user_id,
        context_id,
        op_id,
        et_price_i32,
        return_price_i32,
        parent.price,
    )
    .await?;

    let touched_cash_ids = insert_exchange_rows_and_projections_tx(
        tx,
        &input,
        user_id,
        context_id,
        op_id,
        et_record.id,
        &entity_name,
        &parent,
        old_cash_ids,
    )
    .await?;

    for cid in touched_cash_ids {
        sync_exchange_projection_cash_tx(tx, cid, &parent, &entity_name).await?;
    }

    let normalized_intent = input
        .friend_notification_intent
        .as_deref()
        .map(str::trim)
        .filter(|s| matches!(*s, "loan" | "reimbursement"));
    if input.transactable_type == "CashTransaction"
        && let Some(intent_val) = normalized_intent
    {
        sqlx::query(
            "UPDATE cash_transactions SET friend_notification_intent = $1, updated_at = NOW() \
             WHERE id = $2 AND user_id = $3 AND context_id = $4",
        )
        .bind(intent_val)
        .bind(input.transactable_id)
        .bind(user_id)
        .bind(context_id)
        .execute(&mut **tx)
        .await?;
    }

    let effective_intent = normalized_intent.or(parent.friend_notification_intent.as_deref());
    let created_exchanges = fetch_exchanges_for_et_tx(tx, et_record.id).await?;
    if !created_exchanges.is_empty() || effective_intent.is_some() {
        let action_str = if was_update { "update" } else { "create" };
        emit_friend_exchange_notification_tx(
            tx,
            &FriendNotificationParams {
                sender_id: user_id,
                sender_context_id: context_id,
                entity_id: input.entity_id,
                transactable_type: &input.transactable_type,
                transactable_id: input.transactable_id,
                description: &parent.description,
                exchanges: &created_exchanges,
                action: action_str,
                op_id,
                intent: effective_intent,
                parent_date: parent.date,
                parent_paid: parent.paid,
            },
        )
        .await?;
    }

    let final_status = recompute_entity_transaction_status_tx(tx, et_record.id).await?;
    let mut refreshed = et_record;
    final_status.as_str().clone_into(&mut refreshed.status);
    crate::repos::entities::refresh_entity_aggregates_tx(tx.as_mut(), user_id, input.entity_id)
        .await?;

    Ok(Ok(EntityTransactionWithExchanges {
        entity_transaction: refreshed,
        exchanges: created_exchanges,
    }))
}

async fn validate_upsert_input_conn(
    conn: &mut PgConnection,
    user_id: i64,
    context_id: i64,
    input: &UpsertEntityTransactionInput,
) -> Result<Result<(ParentInfo, String, i32, i32), ExchangeError>, DbError> {
    if !matches!(
        input.transactable_type.as_str(),
        "CashTransaction" | "CardTransaction" | "LineItem"
    ) {
        return Ok(Err(ExchangeError::InvalidTransactableType));
    }

    let Some(parent) = load_parent_info_conn(
        conn,
        user_id,
        context_id,
        &input.transactable_type,
        input.transactable_id,
    )
    .await?
    else {
        return Ok(Err(ExchangeError::TransactableNotFound));
    };

    if parent.line_item_kind.as_deref() == Some("discount") {
        return Ok(Err(ExchangeError::DiscountEntityForbidden));
    }

    let Some(entity_name) = sqlx::query_scalar::<_, String>(
        "SELECT entity_name FROM entities WHERE id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind(input.entity_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(Err(ExchangeError::EntityNotFound));
    };

    let Ok(et_price_i32) = cents_to_pg(input.price) else {
        return Ok(Err(ExchangeError::InvalidPrice));
    };
    let Ok(return_price_i32) = cents_to_pg(input.price_to_be_returned) else {
        return Ok(Err(ExchangeError::InvalidPrice));
    };

    let mut exchange_sum = 0_i64;
    for ex in &input.exchanges {
        if cents_to_pg(ex.price).is_err() {
            return Ok(Err(ExchangeError::InvalidPrice));
        }
        exchange_sum = exchange_sum.saturating_add(ex.price.as_i64());
        if ex.bound_type == ExchangeBoundType::CardBound && parent.card_kind != Some(CardKind::Credit) {
            return Ok(Err(ExchangeError::CardBoundRequiresCreditCard));
        }
    }

    if input.transactable_type == "LineItem"
        && !input.exchanges.is_empty()
        && exchange_sum != i64::from(return_price_i32)
    {
        return Ok(Err(ExchangeError::ExchangeScheduleMismatch));
    }

    Ok(Ok((parent, entity_name, et_price_i32, return_price_i32)))
}

async fn prepare_existing_et_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: &UpsertEntityTransactionInput,
) -> Result<Result<(Option<EntityTransactionRecord>, BTreeSet<i64>), ExchangeError>, DbError> {
    let existing_et: Option<EntityTransactionRecord> = sqlx::query_as(
        "SELECT id, entity_id, transactable_type, transactable_id, is_payer, status, \
                price, price_to_be_returned, exchanges_count, loan_return_percentage::float8 \
         FROM entity_transactions \
         WHERE entity_id = $1 AND transactable_type = $2 AND transactable_id = $3 LIMIT 1",
    )
    .bind(input.entity_id)
    .bind(&input.transactable_type)
    .bind(input.transactable_id)
    .fetch_optional(&mut **tx)
    .await?;

    let mut old_cash_ids = BTreeSet::new();
    if let Some(et) = &existing_et {
        let existing_exchanges = fetch_exchanges_for_et_tx(tx, et.id).await?;
        for ex in existing_exchanges {
            if let Some(cid) = ex.cash_transaction_id {
                old_cash_ids.insert(cid);
                if !input.historical_correction_confirmation
                    && cash_transaction_has_paid_history_tx(tx, cid).await?
                {
                    return Ok(Err(ExchangeError::PaidProjectionLocked));
                }
            }
        }
        sqlx::query("DELETE FROM exchanges WHERE entity_transaction_id = $1")
            .bind(et.id)
            .execute(&mut **tx)
            .await?;
    }

    Ok(Ok((existing_et, old_cash_ids)))
}

#[allow(clippy::too_many_arguments)]
async fn upsert_entity_transaction_row_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    existing_et: Option<EntityTransactionRecord>,
    input: &UpsertEntityTransactionInput,
    user_id: i64,
    context_id: i64,
    op_id: Uuid,
    et_price_i32: i32,
    return_price_i32: i32,
    parent_price: i32,
) -> Result<EntityTransactionRecord, DbError> {
    let pct = compute_loan_return_percentage(
        input.price_to_be_returned,
        Cents::from(parent_price),
    );
    let is_payer = return_price_i32 != 0;
    let ex_count_i32 = i32::try_from(input.exchanges.len()).unwrap_or(0);

    if let Some(existing) = existing_et {
        let updated = sqlx::query_as::<_, EntityTransactionRecord>(
            "UPDATE entity_transactions \
             SET is_payer = $1, price = $2, price_to_be_returned = $3, \
                 exchanges_count = $4, loan_return_percentage = $5, updated_at = NOW() \
             WHERE id = $6 \
             RETURNING id, entity_id, transactable_type, transactable_id, is_payer, status, \
                       price, price_to_be_returned, exchanges_count, loan_return_percentage::float8",
        )
        .bind(is_payer)
        .bind(et_price_i32)
        .bind(return_price_i32)
        .bind(ex_count_i32)
        .bind(pct)
        .bind(existing.id)
        .fetch_one(&mut **tx)
        .await?;

        record_audit_snapshot(
            tx,
            "EntityTransaction",
            updated.id,
            AuditEventKind::Update,
            user_id,
            context_id,
            op_id,
            json!({ "id": updated.id, "price": updated.price, "price_to_be_returned": updated.price_to_be_returned }),
        )
        .await?;
        return Ok(updated);
    }

    let created = sqlx::query_as::<_, EntityTransactionRecord>(
        "INSERT INTO entity_transactions \
            (entity_id, transactable_type, transactable_id, is_payer, status, price, \
             price_to_be_returned, exchanges_count, loan_return_percentage, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'pending', $5, $6, $7, $8, NOW(), NOW()) \
         RETURNING id, entity_id, transactable_type, transactable_id, is_payer, status, \
                   price, price_to_be_returned, exchanges_count, loan_return_percentage::float8",
    )
    .bind(input.entity_id)
    .bind(&input.transactable_type)
    .bind(input.transactable_id)
    .bind(is_payer)
    .bind(et_price_i32)
    .bind(return_price_i32)
    .bind(ex_count_i32)
    .bind(pct)
    .fetch_one(&mut **tx)
    .await?;

    record_audit_snapshot(
        tx,
        "EntityTransaction",
        created.id,
        AuditEventKind::Create,
        user_id,
        context_id,
        op_id,
        json!({ "id": created.id, "entity_id": created.entity_id, "price": created.price }),
    )
    .await?;
    Ok(created)
}

#[allow(clippy::too_many_arguments)]
async fn insert_exchange_rows_and_projections_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: &UpsertEntityTransactionInput,
    user_id: i64,
    context_id: i64,
    op_id: Uuid,
    et_id: i64,
    entity_name: &str,
    parent: &ParentInfo,
    mut touched_cash_ids: BTreeSet<i64>,
) -> Result<BTreeSet<i64>, DbError> {
    let ex_count_i32 = i32::try_from(input.exchanges.len()).unwrap_or(0);
    for (idx, item) in input.exchanges.iter().enumerate() {
        let num = i32::try_from(idx + 1).unwrap_or(1);
        let p_i32 = cents_to_pg(item.price).expect("pre-validated");
        let local_time = item
            .time
            .unwrap_or_else(|| NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default());
        let ex_month = item
            .month
            .unwrap_or_else(|| i32::try_from(item.date.month()).unwrap_or(1));
        let ex_year = item.year.unwrap_or_else(|| item.date.year());
        let (effective_date, effective_time) = if item.bound_type == ExchangeBoundType::CardBound
            && let Some(due_day) = parent.card_due_date_day
        {
            (
                clamped_due_date(ex_year, ex_month, due_day),
                item.time.or_else(|| NaiveTime::from_hms_opt(0, 0, 0)),
            )
        } else {
            (item.date, Some(local_time))
        };
        let ts = brasilia_naive_to_utc_naive(
            effective_date.and_time(effective_time.unwrap_or(local_time)),
        );

        let cash_tx_id = if item.exchange_type == ExchangeType::Monetary {
            let cid = find_or_create_exchange_projection_tx(
                tx,
                user_id,
                context_id,
                &input.transactable_type,
                input.transactable_id,
                input.entity_id,
                entity_name,
                item.bound_type,
                parent,
                effective_date,
                effective_time,
                ex_month,
                ex_year,
            )
            .await?;
            touched_cash_ids.insert(cid);
            Some(cid)
        } else {
            None
        };

        let exchange_id: i64 = sqlx::query_scalar(
            "INSERT INTO exchanges \
                (entity_transaction_id, cash_transaction_id, bound_type, exchange_type, number, \
                 starting_price, price, exchanges_count, date, month, year, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $6, $7, $8, $9, $10, NOW(), NOW()) RETURNING id",
        )
        .bind(et_id)
        .bind(cash_tx_id)
        .bind(item.bound_type.as_str())
        .bind(item.exchange_type.as_str())
        .bind(num)
        .bind(p_i32)
        .bind(ex_count_i32)
        .bind(ts)
        .bind(ex_month)
        .bind(ex_year)
        .fetch_one(&mut **tx)
        .await?;

        record_audit_snapshot(
            tx,
            "Exchange",
            exchange_id,
            AuditEventKind::Create,
            user_id,
            context_id,
            op_id,
            json!({ "id": exchange_id, "entity_transaction_id": et_id, "price": p_i32 }),
        )
        .await?;
    }
    Ok(touched_cash_ids)
}

pub async fn delete_entity_transaction(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    entity_transaction_id: i64,
    historical_correction_confirmation: bool,
) -> Result<Result<(), ExchangeError>, DbError> {
    let mut tx = pool.begin().await?;
    let op = begin_audit_operation_tx(
        &mut tx,
        BeginAuditOperationInput {
            actor_id: Some(user_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::Api,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({ "action": "delete_entity_transaction", "id": entity_transaction_id }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    if let Err(err) = delete_entity_transaction_by_id_tx(
        &mut tx,
        user_id,
        context_id,
        op.id,
        entity_transaction_id,
        historical_correction_confirmation,
    )
    .await?
    {
        return Ok(Err(err));
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;
    Ok(Ok(()))
}

pub(crate) async fn delete_entity_transaction_by_id_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    op_id: Uuid,
    entity_transaction_id: i64,
    historical_correction_confirmation: bool,
) -> Result<Result<(), ExchangeError>, DbError> {
    let et = sqlx::query_as::<_, EntityTransactionRecord>(
        "SELECT et.id, et.entity_id, et.transactable_type, et.transactable_id, et.is_payer, et.status, \
                et.price, et.price_to_be_returned, et.exchanges_count, et.loan_return_percentage::float8 \
         FROM entity_transactions et \
         JOIN entities e ON e.id = et.entity_id \
         WHERE et.id = $1 AND e.user_id = $2 LIMIT 1",
    )
    .bind(entity_transaction_id)
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?;

    let Some(et) = et else {
        return Ok(Err(ExchangeError::EntityTransactionNotFound));
    };

    let Some(parent) = load_parent_info_conn(
        tx,
        user_id,
        context_id,
        &et.transactable_type,
        et.transactable_id,
    )
    .await?
    else {
        return Ok(Err(ExchangeError::EntityTransactionNotFound));
    };

    let entity_name: String = sqlx::query_scalar("SELECT entity_name FROM entities WHERE id = $1")
        .bind(et.entity_id)
        .fetch_one(&mut **tx)
        .await?;

    let exchanges = fetch_exchanges_for_et_tx(tx, et.id).await?;
    let Some(touched_cash_ids) =
        collect_unlocked_cash_ids_tx(tx, &exchanges, historical_correction_confirmation).await?
    else {
        return Ok(Err(ExchangeError::PaidProjectionLocked));
    };

    record_audit_snapshot(
        tx,
        "EntityTransaction",
        et.id,
        AuditEventKind::Destroy,
        user_id,
        context_id,
        op_id,
        json!({ "id": et.id, "entity_id": et.entity_id, "price": et.price }),
    )
    .await?;

    sqlx::query("DELETE FROM exchanges WHERE entity_transaction_id = $1")
        .bind(et.id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM entity_transactions WHERE id = $1")
        .bind(et.id)
        .execute(&mut **tx)
        .await?;

    for cid in touched_cash_ids {
        sync_exchange_projection_cash_tx(tx, cid, &parent, &entity_name).await?;
    }
    crate::repos::entities::refresh_entity_aggregates_tx(tx.as_mut(), user_id, et.entity_id)
        .await?;

    if !exchanges.is_empty() || parent.friend_notification_intent.is_some() {
        emit_friend_exchange_notification_tx(
            tx,
            &FriendNotificationParams {
                sender_id: user_id,
                sender_context_id: context_id,
                entity_id: et.entity_id,
                transactable_type: &et.transactable_type,
                transactable_id: et.transactable_id,
                description: &parent.description,
                exchanges: &exchanges,
                action: "destroy",
                op_id,
                intent: parent.friend_notification_intent.as_deref(),
                parent_date: parent.date,
                parent_paid: parent.paid,
            },
        )
        .await?;
    }

    Ok(Ok(()))
}

async fn collect_unlocked_cash_ids_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    exchanges: &[ExchangeRecord],
    historical_correction_confirmation: bool,
) -> Result<Option<BTreeSet<i64>>, DbError> {
    let mut touched_cash_ids = BTreeSet::new();
    for ex in exchanges {
        if let Some(cid) = ex.cash_transaction_id {
            touched_cash_ids.insert(cid);
            if !historical_correction_confirmation
                && cash_transaction_has_paid_history_tx(tx, cid).await?
            {
                return Ok(None);
            }
        }
    }
    Ok(Some(touched_cash_ids))
}

async fn load_parent_info_conn(
    conn: &mut PgConnection,
    user_id: i64,
    context_id: i64,
    transactable_type: &str,
    transactable_id: i64,
) -> Result<Option<ParentInfo>, DbError> {
    if transactable_type == "CashTransaction" {
        type CashParentRow = (String, i32, NaiveDateTime, bool, Option<i64>, Option<String>);
        let row: Option<CashParentRow> = sqlx::query_as(
            "SELECT description, price, date, COALESCE(paid, false), user_bank_account_id, friend_notification_intent \
             FROM cash_transactions \
             WHERE id = $1 AND user_id = $2 AND context_id = $3 LIMIT 1",
        )
        .bind(transactable_id)
        .bind(user_id)
        .bind(context_id)
        .fetch_optional(&mut *conn)
        .await?;
        return Ok(row.map(
            |(description, price, date, paid, user_bank_account_id, friend_notification_intent)| {
                ParentInfo {
                    description,
                    price,
                    date: Some(date),
                    paid,
                    user_bank_account_id,
                    user_card_id: None,
                    card_kind: None,
                    card_name: None,
                    card_due_date_day: None,
                    line_item_kind: None,
                    friend_notification_intent,
                }
            },
        ));
    }

    if transactable_type == "CardTransaction" {
        let row: Option<(String, i32, i64, String, String, Option<i32>)> = sqlx::query_as(
            "SELECT ct.description, ct.price, uc.id, uc.card_kind, uc.user_card_name, uc.due_date_day \
             FROM card_transactions ct \
             JOIN user_cards uc ON uc.id = ct.user_card_id \
             WHERE ct.id = $1 AND ct.user_id = $2 AND ct.context_id = $3 LIMIT 1",
        )
        .bind(transactable_id)
        .bind(user_id)
        .bind(context_id)
        .fetch_optional(&mut *conn)
        .await?;
        return Ok(row.map(|(description, price, uc_id, kind, cname, due_date_day)| ParentInfo {
            description,
            price,
            date: None,
            paid: false,
            user_bank_account_id: None,
            user_card_id: Some(uc_id),
            card_kind: CardKind::parse(&kind),
            card_name: Some(cname),
            card_due_date_day: due_date_day,
            line_item_kind: None,
            friend_notification_intent: None,
        }));
    }

    if transactable_type == "LineItem" {
        let li: Option<(String, String, i32, String, Option<String>)> = sqlx::query_as(
            "SELECT transactable_type, description, price, item_kind, friend_notification_intent \
             FROM line_items WHERE id = $1 LIMIT 1",
        )
        .bind(transactable_id)
        .fetch_optional(&mut *conn)
        .await?;
        let Some((p_type, li_desc, li_price, item_kind, intent)) = li else {
            return Ok(None);
        };
        let li_parent_id: i64 = sqlx::query_scalar(
            "SELECT transactable_id FROM line_items WHERE id = $1 LIMIT 1",
        )
        .bind(transactable_id)
        .fetch_one(&mut *conn)
        .await?;
        let Some(mut base) =
            Box::pin(load_parent_info_conn(conn, user_id, context_id, &p_type, li_parent_id)).await?
        else {
            return Ok(None);
        };
        base.description = format!("{} / {li_desc}", base.description);
        base.price = li_price;
        base.line_item_kind = Some(item_kind);
        base.friend_notification_intent = intent;
        return Ok(Some(base));
    }

    Ok(None)
}

async fn fetch_exchanges_for_et(
    pool: &PgPool,
    entity_transaction_id: i64,
) -> Result<Vec<ExchangeRecord>, DbError> {
    sqlx::query_as::<_, ExchangeRecord>(
        "SELECT e.id, e.entity_transaction_id, e.cash_transaction_id, \
                COALESCE(ci.paid, ct.paid) AS cash_transaction_paid, \
                e.bound_type, e.exchange_type, \
                e.number, e.starting_price, e.price, e.exchanges_count, e.date, e.month, e.year \
         FROM exchanges e \
         LEFT JOIN cash_transactions ct ON ct.id = e.cash_transaction_id \
         LEFT JOIN installments ci ON ci.installment_type = 'CashInstallment' \
           AND ci.cash_transaction_id = e.cash_transaction_id \
           AND ci.number = e.number \
         WHERE e.entity_transaction_id = $1 ORDER BY e.number ASC, e.id ASC",
    )
    .bind(entity_transaction_id)
    .fetch_all(pool)
    .await
    .map_err(DbError::Sqlx)
}

pub(crate) async fn fetch_exchanges_for_et_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    entity_transaction_id: i64,
) -> Result<Vec<ExchangeRecord>, DbError> {
    sqlx::query_as::<_, ExchangeRecord>(
        "SELECT e.id, e.entity_transaction_id, e.cash_transaction_id, \
                COALESCE(ci.paid, ct.paid) AS cash_transaction_paid, \
                e.bound_type, e.exchange_type, \
                e.number, e.starting_price, e.price, e.exchanges_count, e.date, e.month, e.year \
         FROM exchanges e \
         LEFT JOIN cash_transactions ct ON ct.id = e.cash_transaction_id \
         LEFT JOIN installments ci ON ci.installment_type = 'CashInstallment' \
           AND ci.cash_transaction_id = e.cash_transaction_id \
           AND ci.number = e.number \
         WHERE e.entity_transaction_id = $1 ORDER BY e.number ASC, e.id ASC",
    )
    .bind(entity_transaction_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

#[allow(clippy::too_many_arguments)]
async fn find_or_create_exchange_projection_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    transactable_type: &str,
    transactable_id: i64,
    entity_id: i64,
    entity_name: &str,
    bound_type: ExchangeBoundType,
    parent: &ParentInfo,
    ex_date: NaiveDate,
    ex_time: Option<NaiveTime>,
    ex_month: i32,
    ex_year: i32,
) -> Result<i64, DbError> {
    if bound_type == ExchangeBoundType::CardBound {
        let card_name = parent.card_name.as_deref().unwrap_or("Card");
        let desc = format_card_bound_projection_description(ex_month, ex_year, entity_name, card_name);
        if let Some(existing_id) = sqlx::query_scalar::<_, i64>(
            "SELECT ct.id FROM cash_transactions ct \
             JOIN exchanges e ON e.cash_transaction_id = ct.id \
             JOIN entity_transactions et ON et.id = e.entity_transaction_id \
             WHERE ct.user_id = $1 AND ct.context_id = $2 AND ct.cash_transaction_type = 'Exchange' \
               AND ct.user_card_id = $3 AND ct.month = $4 AND ct.year = $5 \
               AND et.entity_id = $6 \
             ORDER BY ct.id ASC LIMIT 1",
        )
        .bind(user_id)
        .bind(context_id)
        .bind(parent.user_card_id)
        .bind(ex_month)
        .bind(ex_year)
        .bind(entity_id)
        .fetch_optional(&mut **tx)
        .await?
        {
            return Ok(existing_id);
        }

        return insert_exchange_cash_tx(
            tx,
            user_id,
            context_id,
            &desc,
            None,
            parent.user_card_id,
            None,
            None,
            entity_id,
            ex_date,
            ex_time,
            ex_month,
            ex_year,
        )
        .await;
    }

    if let Some(existing_id) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 AND cash_transaction_type = 'Exchange' \
           AND reference_transactable_type = $3 AND reference_transactable_id = $4 \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(transactable_type)
    .bind(transactable_id)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(existing_id);
    }

    insert_exchange_cash_tx(
        tx,
        user_id,
        context_id,
        &parent.description,
        parent.user_bank_account_id,
        parent.user_card_id,
        Some(transactable_type),
        Some(transactable_id),
        entity_id,
        ex_date,
        ex_time,
        ex_month,
        ex_year,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn insert_exchange_cash_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    description: &str,
    user_bank_account_id: Option<i64>,
    user_card_id: Option<i64>,
    ref_type: Option<&str>,
    ref_id: Option<i64>,
    entity_id: i64,
    date: NaiveDate,
    time: Option<NaiveTime>,
    month: i32,
    year: i32,
) -> Result<i64, DbError> {
    let local_time = time.unwrap_or_else(|| NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default());
    let ts = brasilia_naive_to_utc_naive(date.and_time(local_time));

    let cash_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
            (user_id, context_id, user_bank_account_id, user_card_id, reference_transactable_type, reference_transactable_id, \
             description, date, month, year, starting_price, price, paid, imported, \
             cash_transaction_type, cash_installments_count, created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 0, 0, false, false, 'Exchange', 0, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(user_bank_account_id)
    .bind(user_card_id)
    .bind(ref_type)
    .bind(ref_id)
    .bind(description)
    .bind(ts)
    .bind(month)
    .bind(year)
    .fetch_one(&mut **tx)
    .await?;

    let cat_id = ensure_cat_tx(tx, user_id, "EXCHANGE RETURN").await?;
    sqlx::query(
        "INSERT INTO category_transactions \
            (category_id, transactable_type, transactable_id, created_at, updated_at) \
         VALUES ($1, 'CashTransaction', $2, NOW(), NOW())",
    )
    .bind(cat_id)
    .bind(cash_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO entity_transactions \
            (entity_id, transactable_type, transactable_id, is_payer, status, price, \
             price_to_be_returned, exchanges_count, loan_return_percentage, created_at, updated_at) \
         VALUES ($1, 'CashTransaction', $2, false, 'pending', 0, 0, 0, 100.0, NOW(), NOW())",
    )
    .bind(entity_id)
    .bind(cash_id)
    .execute(&mut **tx)
    .await?;

    Ok(cash_id)
}

async fn ensure_cat_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    name: &str,
) -> Result<i64, DbError> {
    if let Some(id) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM categories WHERE user_id = $1 AND category_name = $2 LIMIT 1",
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

#[allow(clippy::too_many_lines)]
async fn sync_exchange_projection_cash_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_tx_id: i64,
    parent: &ParentInfo,
    entity_name: &str,
) -> Result<(), DbError> {
    let linked = sqlx::query_as::<_, ExchangeRecord>(
        "SELECT id, entity_transaction_id, cash_transaction_id, \
                NULL::boolean AS cash_transaction_paid, \
                bound_type, exchange_type, \
                number, starting_price, price, exchanges_count, date, month, year \
         FROM exchanges WHERE cash_transaction_id = $1 AND exchange_type = 'monetary' \
         ORDER BY date ASC, number ASC, id ASC",
    )
    .bind(cash_tx_id)
    .fetch_all(&mut **tx)
    .await?;

    let sum_price: i64 = linked.iter().map(|e| i64::from(e.price)).sum();
    if linked.is_empty() || sum_price == 0 {
        delete_empty_exchange_projection_tx(tx, cash_tx_id).await?;
        return Ok(());
    }

    let first = &linked[0];
    let is_card_bound = first.bound_type == ExchangeBoundType::CardBound.as_str();
    let desc = if is_card_bound {
        format_card_bound_projection_description(
            first.month,
            first.year,
            entity_name,
            parent.card_name.as_deref().unwrap_or("Card"),
        )
    } else {
        parent.description.clone()
    };

    let sum_i32 = i32::try_from(sum_price).map_err(|_| DbError::InvalidPoolSetting {
        detail: "exchange projection total overflow",
    })?;

    let existing_paid_rows: Vec<(i32, bool)> = sqlx::query_as(
        "SELECT number, COALESCE(paid, false) FROM installments \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
    )
    .bind(cash_tx_id)
    .fetch_all(&mut **tx)
    .await?;
    let existing_paid_by_number: std::collections::HashMap<i32, bool> =
        existing_paid_rows.into_iter().collect();

    sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
    )
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;

    let inst_count = if is_card_bound {
        1_i32
    } else {
        i32::try_from(linked.len()).unwrap_or(1)
    };

    let projection_date = if is_card_bound {
        let due_day = match parent.card_due_date_day {
            Some(d) => Some(d),
            None => sqlx::query_scalar::<_, Option<i32>>(
                "SELECT uc.due_date_day FROM cash_transactions ct \
                 JOIN user_cards uc ON uc.id = ct.user_card_id \
                 WHERE ct.id = $1 LIMIT 1",
            )
            .bind(cash_tx_id)
            .fetch_optional(&mut **tx)
            .await?
            .flatten(),
        };
        if let Some(d) = due_day {
            brasilia_naive_to_utc_naive(
                clamped_due_date(first.year, first.month, d)
                    .and_hms_opt(0, 0, 0)
                    .unwrap_or_default(),
            )
        } else {
            first.date
        }
    } else {
        first.date
    };

    let all_paid = if is_card_bound {
        let inst_paid = existing_paid_by_number.get(&1).copied().unwrap_or(false);
        sqlx::query(
            "INSERT INTO installments \
                (installment_type, cash_transaction_id, number, date, month, year, \
                 starting_price, price, paid, cash_installments_count, created_at, updated_at) \
             VALUES ('CashInstallment', $1, 1, $2, $3, $4, $5, $5, $6, 1, NOW(), NOW())",
        )
        .bind(cash_tx_id)
        .bind(projection_date)
        .bind(first.month)
        .bind(first.year)
        .bind(sum_i32)
        .bind(inst_paid)
        .execute(&mut **tx)
        .await?;
        inst_paid
    } else {
        let mut all_p = true;
        for (idx, ex) in linked.iter().enumerate() {
            let num = i32::try_from(idx + 1).unwrap_or(1);
            let inst_paid = existing_paid_by_number.get(&num).copied().unwrap_or(false);
            if !inst_paid {
                all_p = false;
            }
            sqlx::query(
                "INSERT INTO installments \
                    (installment_type, cash_transaction_id, number, date, month, year, \
                     starting_price, price, paid, cash_installments_count, created_at, updated_at) \
                 VALUES ('CashInstallment', $1, $2, $3, $4, $5, $6, $6, $7, $8, NOW(), NOW())",
            )
            .bind(cash_tx_id)
            .bind(num)
            .bind(ex.date)
            .bind(ex.month)
            .bind(ex.year)
            .bind(ex.price)
            .bind(inst_paid)
            .bind(inst_count)
            .execute(&mut **tx)
            .await?;
        }
        all_p
    };

    sqlx::query(
        "UPDATE cash_transactions \
         SET description = $1, starting_price = $2, price = $2, date = $3, month = $4, \
             year = $5, cash_installments_count = $6, paid = $7, \
             user_bank_account_id = COALESCE($8, user_bank_account_id), updated_at = NOW() \
         WHERE id = $9",
    )
    .bind(desc)
    .bind(sum_i32)
    .bind(projection_date)
    .bind(first.month)
    .bind(first.year)
    .bind(inst_count)
    .bind(all_paid)
    .bind(parent.user_bank_account_id)
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;

    if let Some((uid, bank_id)) = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT user_id, user_bank_account_id FROM cash_transactions WHERE id = $1 LIMIT 1",
    )
    .bind(cash_tx_id)
    .fetch_optional(&mut **tx)
    .await?
    {
        let bank_ids: Vec<i64> = bank_id.into_iter().collect();
        sync_cash_tx_rollups_tx(tx, uid, cash_tx_id, &bank_ids, &[], &[]).await?;
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn find_or_create_card_bound_exchange_cash_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    user_card_id: i64,
    card_name: &str,
    entity_id: i64,
    entity_name: &str,
    due_date: NaiveDate,
    month: i32,
    year: i32,
) -> Result<i64, DbError> {
    if let Some(existing_id) = sqlx::query_scalar::<_, i64>(
        "SELECT ct.id FROM cash_transactions ct \
         JOIN exchanges e ON e.cash_transaction_id = ct.id \
         JOIN entity_transactions et ON et.id = e.entity_transaction_id \
         WHERE ct.user_id = $1 AND ct.context_id = $2 AND ct.cash_transaction_type = 'Exchange' \
           AND ct.user_card_id = $3 AND ct.month = $4 AND ct.year = $5 \
           AND et.entity_id = $6 \
         ORDER BY ct.id ASC LIMIT 1",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(user_card_id)
    .bind(month)
    .bind(year)
    .bind(entity_id)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(existing_id);
    }

    let desc = format_card_bound_projection_description(month, year, entity_name, card_name);
    insert_exchange_cash_tx(
        tx,
        user_id,
        context_id,
        &desc,
        None,
        Some(user_card_id),
        None,
        None,
        entity_id,
        due_date,
        None,
        month,
        year,
    )
    .await
}

pub(crate) async fn resync_card_bound_exchange_projection_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_tx_id: i64,
    card_name: &str,
    entity_name: &str,
) -> Result<(), DbError> {
    let parent = ParentInfo {
        description: String::new(),
        price: 0,
        date: None,
        paid: false,
        user_bank_account_id: None,
        user_card_id: None,
        card_kind: Some(CardKind::Credit),
        card_name: Some(card_name.to_owned()),
        card_due_date_day: None,
        line_item_kind: None,
        friend_notification_intent: None,
    };
    sync_exchange_projection_cash_tx(tx, cash_tx_id, &parent, entity_name).await
}

async fn delete_empty_exchange_projection_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_tx_id: i64,
) -> Result<(), DbError> {
    let meta: Option<(i64, Option<i64>)> = sqlx::query_as(
        "SELECT user_id, user_bank_account_id FROM cash_transactions WHERE id = $1 LIMIT 1",
    )
    .bind(cash_tx_id)
    .fetch_optional(&mut **tx)
    .await?;
    let (cats, ents) = collect_tx_allocation_ids_tx(tx, "CashTransaction", cash_tx_id).await?;
    sqlx::query(
        "DELETE FROM category_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "DELETE FROM entity_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
    )
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM cash_transactions WHERE id = $1")
        .bind(cash_tx_id)
        .execute(&mut **tx)
        .await?;
    if let Some((uid, bank_opt)) = meta {
        sync_category_and_entity_rollups_tx(tx, uid, &cats, &ents).await?;
        if let Some(bid) = bank_opt {
            sync_user_bank_account_counters_tx(tx, bid).await?;
        }
    }
    Ok(())
}

async fn recompute_entity_transaction_status_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    entity_transaction_id: i64,
) -> Result<EntityTxStatus, DbError> {
    let all_done: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS( \
            SELECT 1 FROM exchanges e \
            LEFT JOIN cash_transactions ct ON ct.id = e.cash_transaction_id \
            WHERE e.entity_transaction_id = $1 \
              AND e.exchange_type = 'monetary' \
              AND COALESCE(ct.paid, false) = false \
        )",
    )
    .bind(entity_transaction_id)
    .fetch_one(&mut **tx)
    .await?;

    let status = if all_done {
        EntityTxStatus::Finished
    } else {
        EntityTxStatus::Pending
    };

    sqlx::query("UPDATE entity_transactions SET status = $1, updated_at = NOW() WHERE id = $2")
        .bind(status.as_str())
        .bind(entity_transaction_id)
        .execute(&mut **tx)
        .await?;

    Ok(status)
}

#[allow(clippy::too_many_arguments)]
async fn record_audit_snapshot(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item_type: &str,
    item_id: i64,
    event: AuditEventKind,
    user_id: i64,
    context_id: i64,
    operation_id: Uuid,
    object: serde_json::Value,
) -> Result<(), DbError> {
    record_audit_version_tx(
        tx,
        RecordAuditVersionInput {
            item_type: item_type.to_owned(),
            item_subtype: None,
            item_id,
            event,
            whodunnit: Some(user_id.to_string()),
            object: Some(object),
            object_changes: None,
            operation_id,
            owner_id: user_id,
            context_id: Some(context_id),
            mutation_source: MutationSource::Api,
            metadata: json!({}),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit snapshot overflow",
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exchange_types_and_bounds() {
        assert_eq!(ExchangeType::parse("monetary"), Some(ExchangeType::Monetary));
        assert_eq!(
            ExchangeBoundType::parse("card_bound"),
            Some(ExchangeBoundType::CardBound)
        );
        assert_eq!(ExchangeType::parse("unknown"), None);
    }
}
