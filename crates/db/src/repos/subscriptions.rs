use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDateTime};
use finance_domain::{
    AuditEventKind, AuditSource, MutationSource, SubscriptionBulkAction, SubscriptionKind,
    SubscriptionLifecycleEvent, SubscriptionStatus, TextColourMode, assess_contrast,
    expected_kind_for_main_category_family, transition_subscription_status,
};
use serde_json::json;
use sqlx::{FromRow, PgConnection, PgPool};
use thiserror::Error;
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::audits::{
    BeginAuditOperationInput, RecordAuditVersionInput, begin_audit_operation_tx,
    record_audit_version_tx,
};
use crate::repos::cash_transactions::recalculate_context_balances_tx;

#[derive(Debug, Clone, FromRow)]
pub struct SubscriptionRow {
    pub id: i64,
    pub user_id: i64,
    pub context_id: i64,
    pub description: String,
    pub price: i32,
    pub comment: Option<String>,
    pub status: String,
    pub subscription_kind: String,
    pub main_category_id: i64,
    pub main_category_name: String,
    pub main_category_colour: String,
    pub main_category_text_colour_mode: String,
    pub main_category_text_colour: Option<String>,
    pub cash_transactions_count: i32,
    pub card_transactions_count: i32,
}

impl SubscriptionRow {
    #[must_use]
    pub fn resolved_main_category_text_colour(&self) -> String {
        let mode = TextColourMode::parse(&self.main_category_text_colour_mode)
            .unwrap_or(TextColourMode::Automatic);
        assess_contrast(
            &self.main_category_colour,
            mode,
            self.main_category_text_colour.as_deref(),
        )
        .map_or_else(|_| "#ffffff".to_owned(), |a| a.foreground)
    }
}

#[derive(Debug, Clone)]
pub struct SubscriptionDetail {
    pub row: SubscriptionRow,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
}

#[derive(Debug, Clone, FromRow)]
pub struct AttachedTransactionRow {
    pub transactable_type: String,
    pub transactable_id: i64,
    pub description: String,
    pub date: NaiveDateTime,
    pub month: Option<i32>,
    pub year: Option<i32>,
    pub price: i32,
    pub paid: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct SubscriptionFilter {
    pub status: Option<SubscriptionStatus>,
    pub kind: Option<SubscriptionKind>,
    pub search: Option<String>,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
}

#[derive(Debug, Clone)]
pub struct CreateSubscriptionInput {
    pub description: String,
    pub comment: Option<String>,
    pub subscription_kind: SubscriptionKind,
    pub status: SubscriptionStatus,
    pub main_category_id: Option<i64>,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateSubscriptionInput {
    pub description: Option<String>,
    pub comment: Option<Option<String>>,
    pub main_category_id: Option<i64>,
    pub category_ids: Option<Vec<i64>>,
    pub entity_ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SubscriptionError {
    #[error("subscription was not found")]
    NotFound,
    #[error("subscription description cannot be empty")]
    EmptyDescription,
    #[error("main category does not match subscription kind or user ownership")]
    InvalidMainCategory,
    #[error("category does not belong to user")]
    InvalidCategory,
    #[error("entity does not belong to user")]
    InvalidEntity,
    #[error("invalid lifecycle transition for current subscription status")]
    InvalidTransition,
    #[error("income subscriptions only accept CashTransaction links")]
    IncomeCashOnly,
    #[error("transaction was not found in active context")]
    TransactionNotFound,
    #[error("cannot delete subscription while transactions remain attached")]
    CannotDestroyWithTransactions,
    #[error("bulk subscription selection is empty, contains duplicates, or exceeds 100 items")]
    InvalidBulkSelection,
    #[error("bulk action value is invalid")]
    InvalidBulkValue,
}

const SUB_SELECT: &str = "SELECT s.id, s.user_id, s.context_id, s.description, s.price, s.comment, \
    s.status, s.subscription_kind, s.main_category_id, mc.category_name AS main_category_name, \
    mc.colour AS main_category_colour, mc.text_colour_mode AS main_category_text_colour_mode, \
    mc.text_colour AS main_category_text_colour, \
    s.cash_transactions_count, s.card_transactions_count \
    FROM finance_subscriptions s \
    JOIN categories mc ON mc.id = s.main_category_id ";

pub async fn list_subscriptions(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    filter: &SubscriptionFilter,
) -> Result<Vec<SubscriptionDetail>, DbError> {
    let cat_filter = (!filter.category_ids.is_empty()).then_some(&filter.category_ids[..]);
    let ent_filter = (!filter.entity_ids.is_empty()).then_some(&filter.entity_ids[..]);
    let sql = format!(
        "{SUB_SELECT} WHERE s.user_id = $1 AND s.context_id = $2 \
         AND ($3::text IS NULL OR s.status = $3) \
         AND ($4::text IS NULL OR s.subscription_kind = $4) \
         AND ($5::text IS NULL OR s.description ILIKE '%' || $5 || '%' OR COALESCE(s.comment, '') ILIKE '%' || $5 || '%') \
         AND ($6::bigint[] IS NULL OR ( \
           s.main_category_id = ANY($6) OR mc.parent_category_id = ANY($6) \
           OR EXISTS ( \
             SELECT 1 FROM category_transactions ctx \
             LEFT JOIN categories c ON c.id = ctx.category_id \
             WHERE ctx.transactable_type = 'Subscription' AND ctx.transactable_id = s.id \
               AND (ctx.category_id = ANY($6) OR c.parent_category_id = ANY($6)) \
           ) \
         )) \
         AND ($7::bigint[] IS NULL OR EXISTS ( \
           SELECT 1 FROM entity_transactions etx \
           WHERE etx.transactable_type = 'Subscription' AND etx.transactable_id = s.id \
             AND etx.entity_id = ANY($7) \
         )) \
         ORDER BY s.description ASC, s.id ASC"
    );
    let rows = sqlx::query_as::<_, SubscriptionRow>(&sql)
        .bind(user_id)
        .bind(context_id)
        .bind(filter.status.map(SubscriptionStatus::as_str))
        .bind(filter.kind.map(SubscriptionKind::as_str))
        .bind(filter.search.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .bind(cat_filter)
        .bind(ent_filter)
        .fetch_all(pool)
        .await?;

    let mut conn = pool.acquire().await?;
    let mut details = Vec::with_capacity(rows.len());
    for row in rows {
        details.push(hydrate_detail_conn(&mut conn, row).await?);
    }
    Ok(details)
}

pub async fn find_subscription(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    subscription_id: i64,
) -> Result<Option<(SubscriptionDetail, Vec<AttachedTransactionRow>)>, DbError> {
    let sql = format!("{SUB_SELECT} WHERE s.id = $1 AND s.user_id = $2 AND s.context_id = $3 LIMIT 1");
    let Some(row) = sqlx::query_as::<_, SubscriptionRow>(&sql)
        .bind(subscription_id)
        .bind(user_id)
        .bind(context_id)
        .fetch_optional(pool)
        .await?
    else {
        return Ok(None);
    };

    let mut conn = pool.acquire().await?;
    let detail = hydrate_detail_conn(&mut conn, row).await?;
    let cash: Vec<AttachedTransactionRow> = sqlx::query_as(
        "SELECT 'CashTransaction'::text AS transactable_type, id AS transactable_id, \
                description, date, month, year, price, \
                (COALESCE(paid, false) OR EXISTS (SELECT 1 FROM installments WHERE cash_transaction_id = cash_transactions.id AND paid = true)) AS paid \
         FROM cash_transactions WHERE subscription_id = $1 ORDER BY year DESC, month DESC, date DESC, id DESC",
    )
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;
    let card: Vec<AttachedTransactionRow> = sqlx::query_as(
        "SELECT 'CardTransaction'::text AS transactable_type, id AS transactable_id, \
                description, date, month, year, price, \
                (COALESCE(paid, false) OR EXISTS (SELECT 1 FROM installments WHERE card_transaction_id = card_transactions.id AND paid = true)) AS paid \
         FROM card_transactions WHERE subscription_id = $1 ORDER BY year DESC, month DESC, date DESC, id DESC",
    )
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut combined: Vec<AttachedTransactionRow> = cash.into_iter().chain(card).collect();
    combined.sort_by_key(|t| {
        let y = t.year.unwrap_or_else(|| t.date.year());
        let m = t
            .month
            .unwrap_or_else(|| i32::try_from(t.date.month()).unwrap_or(1));
        std::cmp::Reverse((y, m, t.date, t.transactable_id))
    });
    Ok(Some((detail, combined)))
}

pub async fn create_subscription(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: CreateSubscriptionInput,
) -> Result<Result<SubscriptionDetail, SubscriptionError>, DbError> {
    let trimmed = input.description.trim();
    if trimmed.is_empty() || trimmed.len() > 255 {
        return Ok(Err(SubscriptionError::EmptyDescription));
    }

    let mut tx = pool.begin().await?;
    let main_cat_id = match resolve_and_validate_main_category_tx(
        &mut tx,
        user_id,
        input.subscription_kind,
        input.main_category_id,
    )
    .await?
    {
        Ok(id) => id,
        Err(err) => return Ok(Err(err)),
    };

    if let Err(err) = validate_owned_allocations_tx(&mut tx, user_id, &input.category_ids, &input.entity_ids).await? {
        return Ok(Err(err));
    }

    let sub_id: i64 = sqlx::query_scalar(
        "INSERT INTO finance_subscriptions \
            (user_id, context_id, description, comment, price, status, subscription_kind, \
             main_category_id, cash_transactions_count, card_transactions_count, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 0, $5, $6, $7, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(trimmed)
    .bind(input.comment.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(input.status.as_str())
    .bind(input.subscription_kind.as_str())
    .bind(main_cat_id)
    .fetch_one(&mut *tx)
    .await?;

    replace_subscription_allocations_tx(&mut tx, sub_id, &input.category_ids, &input.entity_ids).await?;
    let op_id = begin_sub_op(&mut tx, user_id, context_id, "create_subscription", sub_id).await?;
    record_sub_version(
        &mut tx,
        sub_id,
        AuditEventKind::Create,
        user_id,
        context_id,
        op_id,
        json!({ "id": sub_id, "description": trimmed, "subscription_kind": input.subscription_kind.as_str(), "main_category_id": main_cat_id }),
    )
    .await?;
    tx.commit().await?;

    let (detail, _) = find_subscription(pool, user_id, context_id, sub_id)
        .await?
        .ok_or(DbError::InvalidPoolSetting {
            detail: "created subscription not found",
        })?;
    Ok(Ok(detail))
}

pub async fn update_subscription(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    subscription_id: i64,
    input: UpdateSubscriptionInput,
) -> Result<Result<SubscriptionDetail, SubscriptionError>, DbError> {
    let mut tx = pool.begin().await?;
    let sql = format!("{SUB_SELECT} WHERE s.id = $1 AND s.user_id = $2 AND s.context_id = $3 FOR UPDATE");
    let Some(existing) = sqlx::query_as::<_, SubscriptionRow>(&sql)
        .bind(subscription_id)
        .bind(user_id)
        .bind(context_id)
        .fetch_optional(&mut *tx)
        .await?
    else {
        return Ok(Err(SubscriptionError::NotFound));
    };

    let next_desc = match input.description {
        Some(ref raw) => {
            let t = raw.trim();
            if t.is_empty() || t.len() > 255 {
                return Ok(Err(SubscriptionError::EmptyDescription));
            }
            t.to_owned()
        }
        None => existing.description.clone(),
    };
    let next_comment = match input.comment {
        Some(opt) => opt.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
        None => existing.comment.clone(),
    };

    let existing_kind = SubscriptionKind::parse(&existing.subscription_kind).unwrap_or(SubscriptionKind::Expense);
    let next_main_cat = if let Some(mc_id) = input.main_category_id {
        match resolve_and_validate_main_category_tx(&mut tx, user_id, existing_kind, Some(mc_id)).await? {
            Ok(id) => id,
            Err(err) => return Ok(Err(err)),
        }
    } else {
        existing.main_category_id
    };

    let cur_detail = hydrate_detail_conn(&mut tx, existing.clone()).await?;
    let next_cats = input.category_ids.unwrap_or(cur_detail.category_ids);
    let next_ents = input.entity_ids.unwrap_or(cur_detail.entity_ids);
    if let Err(err) = validate_owned_allocations_tx(&mut tx, user_id, &next_cats, &next_ents).await? {
        return Ok(Err(err));
    }

    sqlx::query(
        "UPDATE finance_subscriptions SET description = $1, comment = $2, main_category_id = $3, updated_at = NOW() WHERE id = $4",
    )
    .bind(&next_desc)
    .bind(&next_comment)
    .bind(next_main_cat)
    .bind(subscription_id)
    .execute(&mut *tx)
    .await?;

    replace_subscription_allocations_tx(&mut tx, subscription_id, &next_cats, &next_ents).await?;
    sync_attached_tx_metadata_tx(&mut tx, subscription_id, &next_desc, next_main_cat, &next_cats, &next_ents).await?;

    let op_id = begin_sub_op(&mut tx, user_id, context_id, "update_subscription", subscription_id).await?;
    record_sub_version(
        &mut tx,
        subscription_id,
        AuditEventKind::Update,
        user_id,
        context_id,
        op_id,
        json!({ "id": subscription_id, "description": existing.description, "main_category_id": existing.main_category_id }),
    )
    .await?;
    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;

    let (detail, _) = find_subscription(pool, user_id, context_id, subscription_id)
        .await?
        .ok_or(DbError::InvalidPoolSetting {
            detail: "updated subscription not found",
        })?;
    Ok(Ok(detail))
}

pub async fn transition_subscription(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    subscription_id: i64,
    event: SubscriptionLifecycleEvent,
) -> Result<Result<SubscriptionDetail, SubscriptionError>, DbError> {
    let mut tx = pool.begin().await?;
    let cur_status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM finance_subscriptions WHERE id = $1 AND user_id = $2 AND context_id = $3 FOR UPDATE",
    )
    .bind(subscription_id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(status_str) = cur_status else {
        return Ok(Err(SubscriptionError::NotFound));
    };
    let parsed = SubscriptionStatus::parse(&status_str).unwrap_or(SubscriptionStatus::Active);
    let Some(next) = transition_subscription_status(parsed, event) else {
        return Ok(Err(SubscriptionError::InvalidTransition));
    };

    sqlx::query("UPDATE finance_subscriptions SET status = $1, updated_at = NOW() WHERE id = $2")
        .bind(next.as_str())
        .bind(subscription_id)
        .execute(&mut *tx)
        .await?;

    let op_id = begin_sub_op(&mut tx, user_id, context_id, "transition_subscription", subscription_id).await?;
    record_sub_version(
        &mut tx,
        subscription_id,
        AuditEventKind::Update,
        user_id,
        context_id,
        op_id,
        json!({ "id": subscription_id, "status": status_str, "next_status": next.as_str(), "event": event.as_str() }),
    )
    .await?;
    tx.commit().await?;

    let (detail, _) = find_subscription(pool, user_id, context_id, subscription_id)
        .await?
        .ok_or(DbError::InvalidPoolSetting {
            detail: "subscription not found",
        })?;
    Ok(Ok(detail))
}

pub async fn attach_transactions_to_subscription(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    subscription_id: i64,
    targets: &[(String, i64)],
) -> Result<Result<SubscriptionDetail, SubscriptionError>, DbError> {
    if targets.is_empty() {
        return Ok(Err(SubscriptionError::TransactionNotFound));
    }

    let mut tx = pool.begin().await?;
    let sql = format!("{SUB_SELECT} WHERE s.id = $1 AND s.user_id = $2 AND s.context_id = $3 FOR UPDATE");
    let Some(sub) = sqlx::query_as::<_, SubscriptionRow>(&sql)
        .bind(subscription_id)
        .bind(user_id)
        .bind(context_id)
        .fetch_optional(&mut *tx)
        .await?
    else {
        return Ok(Err(SubscriptionError::NotFound));
    };

    let detail = hydrate_detail_conn(&mut tx, sub.clone()).await?;
    let op_id = begin_sub_op(&mut tx, user_id, context_id, "attach_subscription", subscription_id).await?;

    for (tx_type, tx_id) in targets {
        if let Err(err) = attach_single_tx_to_sub(
            &mut tx,
            user_id,
            context_id,
            &sub,
            &detail,
            tx_type,
            *tx_id,
            op_id,
        )
        .await?
        {
            return Ok(Err(err));
        }
    }

    refresh_subscription_totals_tx(&mut tx, subscription_id).await?;
    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;

    let (refreshed, _) = find_subscription(pool, user_id, context_id, subscription_id)
        .await?
        .ok_or(DbError::InvalidPoolSetting {
            detail: "subscription not found",
        })?;
    Ok(Ok(refreshed))
}

pub async fn bulk_update_subscriptions(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    ids: &[i64],
    action: SubscriptionBulkAction,
    value: Option<&str>,
) -> Result<Result<usize, SubscriptionError>, DbError> {
    let unique: BTreeSet<i64> = ids.iter().copied().collect();
    if ids.is_empty() || ids.len() > 100 || unique.len() != ids.len() {
        return Ok(Err(SubscriptionError::InvalidBulkSelection));
    }

    let mut tx = pool.begin().await?;
    let locked_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM finance_subscriptions WHERE user_id = $1 AND context_id = $2 AND id = ANY($3) ORDER BY id ASC FOR UPDATE",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(ids)
    .fetch_all(&mut *tx)
    .await?;
    if locked_ids.len() != ids.len() {
        return Ok(Err(SubscriptionError::InvalidBulkSelection));
    }

    if let Err(err) = apply_bulk_action_tx(&mut tx, user_id, context_id, &locked_ids, action, value).await? {
        return Ok(Err(err));
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    if let Some(&first_id) = locked_ids.first() {
        let meta = json!({
            "action": "bulk_update_subscriptions",
            "updated_count": locked_ids.len(),
            "ids": locked_ids,
        });
        if let Ok(op) = begin_audit_operation_tx(
            &mut tx,
            BeginAuditOperationInput {
                actor_id: Some(user_id),
                context_id: Some(context_id),
                request_id: None,
                source: AuditSource::Api,
                parent_operation_id: None,
                rollback_of_operation_id: None,
                selected_version_id: None,
                metadata: meta.clone(),
            },
        )
        .await?
        {
            let _ = record_audit_version_tx(
                &mut tx,
                RecordAuditVersionInput {
                    item_type: "Subscription".to_owned(),
                    item_subtype: None,
                    item_id: first_id,
                    event: AuditEventKind::Update,
                    whodunnit: Some(user_id.to_string()),
                    object: Some(meta.clone()),
                    object_changes: None,
                    operation_id: op.id,
                    owner_id: user_id,
                    context_id: Some(context_id),
                    mutation_source: MutationSource::Api,
                    metadata: meta,
                },
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Ok(locked_ids.len()))
}

pub async fn delete_subscription(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    subscription_id: i64,
) -> Result<Result<(), SubscriptionError>, DbError> {
    let mut tx = pool.begin().await?;
    let counts: Option<(i32, i32, String)> = sqlx::query_as(
        "SELECT cash_transactions_count, card_transactions_count, description \
         FROM finance_subscriptions WHERE id = $1 AND user_id = $2 AND context_id = $3 FOR UPDATE",
    )
    .bind(subscription_id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((cash_cnt, card_cnt, desc)) = counts else {
        return Ok(Err(SubscriptionError::NotFound));
    };
    if cash_cnt + card_cnt > 0 {
        return Ok(Err(SubscriptionError::CannotDestroyWithTransactions));
    }

    let op_id = begin_sub_op(&mut tx, user_id, context_id, "delete_subscription", subscription_id).await?;
    record_sub_version(
        &mut tx,
        subscription_id,
        AuditEventKind::Destroy,
        user_id,
        context_id,
        op_id,
        json!({ "id": subscription_id, "description": desc }),
    )
    .await?;

    sqlx::query("DELETE FROM category_transactions WHERE transactable_type = 'Subscription' AND transactable_id = $1")
        .bind(subscription_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM entity_transactions WHERE transactable_type = 'Subscription' AND transactable_id = $1")
        .bind(subscription_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM finance_subscriptions WHERE id = $1")
        .bind(subscription_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(Ok(()))
}

#[allow(clippy::too_many_arguments)]
async fn attach_single_tx_to_sub(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    sub: &SubscriptionRow,
    detail: &SubscriptionDetail,
    tx_type: &str,
    tx_id: i64,
    op_id: Uuid,
) -> Result<Result<(), SubscriptionError>, DbError> {
    if sub.subscription_kind == "income" && tx_type == "CardTransaction" {
        return Ok(Err(SubscriptionError::IncomeCashOnly));
    }
    let table = match tx_type {
        "CashTransaction" => "cash_transactions",
        "CardTransaction" => "card_transactions",
        _ => return Ok(Err(SubscriptionError::TransactionNotFound)),
    };

    let sql = format!(
        "SELECT description, comment FROM {table} WHERE id = $1 AND user_id = $2 AND context_id = $3 FOR UPDATE"
    );
    let Some((orig_desc, orig_comment)) = sqlx::query_as::<_, (String, Option<String>)>(&sql)
        .bind(tx_id)
        .bind(user_id)
        .bind(context_id)
        .fetch_optional(&mut **tx)
        .await?
    else {
        return Ok(Err(SubscriptionError::TransactionNotFound));
    };

    let merged_comment = append_comment(orig_comment.as_deref(), &orig_desc);
    let upd_sql = format!(
        "UPDATE {table} SET subscription_id = $1, description = $2, comment = $3, updated_at = NOW() WHERE id = $4"
    );
    sqlx::query(&upd_sql)
        .bind(sub.id)
        .bind(&sub.description)
        .bind(&merged_comment)
        .bind(tx_id)
        .execute(&mut **tx)
        .await?;

    let mut desired_cats = detail.category_ids.clone();
    if !desired_cats.contains(&sub.main_category_id) {
        desired_cats.push(sub.main_category_id);
    }
    for cid in desired_cats {
        sqlx::query(
            "INSERT INTO category_transactions (category_id, transactable_type, transactable_id, created_at, updated_at) \
             SELECT $1, $2, $3, NOW(), NOW() \
             WHERE NOT EXISTS(SELECT 1 FROM category_transactions WHERE category_id = $1 AND transactable_type = $2 AND transactable_id = $3)",
        )
        .bind(cid)
        .bind(tx_type)
        .bind(tx_id)
        .execute(&mut **tx)
        .await?;
    }

    for &eid in &detail.entity_ids {
        sqlx::query(
            "INSERT INTO entity_transactions \
                (entity_id, transactable_type, transactable_id, is_payer, status, price, price_to_be_returned, exchanges_count, created_at, updated_at) \
             SELECT $1, $2, $3, false, 'finished', 0, 0, 0, NOW(), NOW() \
             WHERE NOT EXISTS(SELECT 1 FROM entity_transactions WHERE entity_id = $1 AND transactable_type = $2 AND transactable_id = $3)",
        )
        .bind(eid)
        .bind(tx_type)
        .bind(tx_id)
        .execute(&mut **tx)
        .await?;
    }

    record_audit_version_tx(
        tx,
        RecordAuditVersionInput {
            item_type: tx_type.to_owned(),
            item_subtype: None,
            item_id: tx_id,
            event: AuditEventKind::Update,
            whodunnit: Some(user_id.to_string()),
            object: Some(json!({ "id": tx_id, "description": orig_desc })),
            object_changes: None,
            operation_id: op_id,
            owner_id: user_id,
            context_id: Some(context_id),
            mutation_source: MutationSource::Api,
            metadata: json!({ "subscription_id": sub.id }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit snapshot overflow",
    })?;

    Ok(Ok(()))
}

async fn apply_bulk_action_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    ids: &[i64],
    action: SubscriptionBulkAction,
    value: Option<&str>,
) -> Result<Result<(), SubscriptionError>, DbError> {
    let op_id = begin_sub_op(tx, user_id, context_id, "bulk_update_subscriptions", ids[0]).await?;
    match action {
        SubscriptionBulkAction::Status => {
            let Some(ev) = value.and_then(SubscriptionLifecycleEvent::parse) else {
                return Ok(Err(SubscriptionError::InvalidBulkValue));
            };
            for &sid in ids {
                let st: String = sqlx::query_scalar("SELECT status FROM finance_subscriptions WHERE id = $1")
                    .bind(sid)
                    .fetch_one(&mut **tx)
                    .await?;
                let parsed = SubscriptionStatus::parse(&st).unwrap_or(SubscriptionStatus::Active);
                let Some(next) = transition_subscription_status(parsed, ev) else {
                    return Ok(Err(SubscriptionError::InvalidTransition));
                };
                sqlx::query("UPDATE finance_subscriptions SET status = $1, updated_at = NOW() WHERE id = $2")
                    .bind(next.as_str())
                    .bind(sid)
                    .execute(&mut **tx)
                    .await?;
                record_sub_version(tx, sid, AuditEventKind::Update, user_id, context_id, op_id, json!({ "id": sid, "status": st, "next_status": next.as_str() })).await?;
            }
        }
        SubscriptionBulkAction::ReplaceCategory => {
            let Some(cid) = value.and_then(|v| v.trim().parse::<i64>().ok()) else {
                return Ok(Err(SubscriptionError::InvalidBulkValue));
            };
            let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM categories WHERE id = $1 AND user_id = $2 AND active = true)")
                .bind(cid).bind(user_id).fetch_one(&mut **tx).await?;
            if !ok {
                return Ok(Err(SubscriptionError::InvalidBulkValue));
            }
            for &sid in ids {
                replace_subscription_allocations_tx(tx, sid, &[cid], &[]).await?;
                let _ = op_id;
            }
        }
        SubscriptionBulkAction::ClearCategory => {
            for &sid in ids {
                sqlx::query("DELETE FROM category_transactions WHERE transactable_type = 'Subscription' AND transactable_id = $1")
                    .bind(sid).execute(&mut **tx).await?;
            }
        }
        SubscriptionBulkAction::ReplaceEntity => {
            let Some(eid) = value.and_then(|v| v.trim().parse::<i64>().ok()) else {
                return Ok(Err(SubscriptionError::InvalidBulkValue));
            };
            let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM entities WHERE id = $1 AND user_id = $2 AND active = true)")
                .bind(eid).bind(user_id).fetch_one(&mut **tx).await?;
            if !ok {
                return Ok(Err(SubscriptionError::InvalidBulkValue));
            }
            for &sid in ids {
                sqlx::query("DELETE FROM entity_transactions WHERE transactable_type = 'Subscription' AND transactable_id = $1")
                    .bind(sid).execute(&mut **tx).await?;
                sqlx::query("INSERT INTO entity_transactions (entity_id, transactable_type, transactable_id, is_payer, status, price, price_to_be_returned, exchanges_count, created_at, updated_at) VALUES ($1, 'Subscription', $2, false, 'finished', 0, 0, 0, NOW(), NOW())")
                    .bind(eid).bind(sid).execute(&mut **tx).await?;
            }
        }
        SubscriptionBulkAction::ClearEntity => {
            for &sid in ids {
                sqlx::query("DELETE FROM entity_transactions WHERE transactable_type = 'Subscription' AND transactable_id = $1")
                    .bind(sid).execute(&mut **tx).await?;
            }
        }
    }
    Ok(Ok(()))
}

async fn resolve_and_validate_main_category_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    kind: SubscriptionKind,
    requested: Option<i64>,
) -> Result<Result<i64, SubscriptionError>, DbError> {
    if let Some(cid) = requested {
        let info: Option<(String, bool, Option<i64>)> = sqlx::query_as(
            "SELECT category_name, active, parent_category_id FROM categories WHERE id = $1 AND user_id = $2 LIMIT 1",
        )
        .bind(cid)
        .bind(user_id)
        .fetch_optional(&mut **tx)
        .await?;
        let Some((name, active, parent_id)) = info else {
            return Ok(Err(SubscriptionError::InvalidMainCategory));
        };
        if !active {
            return Ok(Err(SubscriptionError::InvalidMainCategory));
        }
        let family_name = if let Some(pid) = parent_id {
            sqlx::query_scalar::<_, String>("SELECT category_name FROM categories WHERE id = $1")
                .bind(pid)
                .fetch_one(&mut **tx)
                .await?
        } else {
            name
        };
        if expected_kind_for_main_category_family(&family_name) != Some(kind) {
            return Ok(Err(SubscriptionError::InvalidMainCategory));
        }
        return Ok(Ok(cid));
    }

    let default_name = match kind {
        SubscriptionKind::Expense => "SUBSCRIPTION",
        SubscriptionKind::Income => "SALARY",
    };
    if let Some(cid) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM categories WHERE user_id = $1 AND category_name = $2 AND parent_category_id IS NULL LIMIT 1",
    )
    .bind(user_id)
    .bind(default_name)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(Ok(cid));
    }

    let new_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, colour, text_colour_mode, created_at, updated_at) \
         VALUES ($1, $2, true, true, '#6366f1', 'automatic', NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(default_name)
    .fetch_one(&mut **tx)
    .await?;
    Ok(Ok(new_id))
}

async fn validate_owned_allocations_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    cat_ids: &[i64],
    ent_ids: &[i64],
) -> Result<Result<(), SubscriptionError>, DbError> {
    if !cat_ids.is_empty() {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM categories WHERE user_id = $1 AND id = ANY($2)",
        )
        .bind(user_id)
        .bind(cat_ids)
        .fetch_one(&mut **tx)
        .await?;
        let uniq_len = cat_ids.iter().copied().collect::<BTreeSet<_>>().len();
        if usize::try_from(count).unwrap_or(0) != uniq_len {
            return Ok(Err(SubscriptionError::InvalidCategory));
        }
    }
    if !ent_ids.is_empty() {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM entities WHERE user_id = $1 AND id = ANY($2)",
        )
        .bind(user_id)
        .bind(ent_ids)
        .fetch_one(&mut **tx)
        .await?;
        let uniq_len = ent_ids.iter().copied().collect::<BTreeSet<_>>().len();
        if usize::try_from(count).unwrap_or(0) != uniq_len {
            return Ok(Err(SubscriptionError::InvalidEntity));
        }
    }
    Ok(Ok(()))
}

async fn replace_subscription_allocations_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    subscription_id: i64,
    cat_ids: &[i64],
    ent_ids: &[i64],
) -> Result<(), DbError> {
    sqlx::query("DELETE FROM category_transactions WHERE transactable_type = 'Subscription' AND transactable_id = $1")
        .bind(subscription_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM entity_transactions WHERE transactable_type = 'Subscription' AND transactable_id = $1")
        .bind(subscription_id)
        .execute(&mut **tx)
        .await?;
    for &cid in cat_ids.iter().collect::<BTreeSet<_>>() {
        sqlx::query("INSERT INTO category_transactions (category_id, transactable_type, transactable_id, created_at, updated_at) VALUES ($1, 'Subscription', $2, NOW(), NOW())")
            .bind(cid)
            .bind(subscription_id)
            .execute(&mut **tx)
            .await?;
    }
    for &eid in ent_ids.iter().collect::<BTreeSet<_>>() {
        sqlx::query("INSERT INTO entity_transactions (entity_id, transactable_type, transactable_id, is_payer, status, price, price_to_be_returned, exchanges_count, created_at, updated_at) VALUES ($1, 'Subscription', $2, false, 'finished', 0, 0, 0, NOW(), NOW())")
            .bind(eid)
            .bind(subscription_id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

async fn sync_attached_tx_metadata_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    subscription_id: i64,
    desc: &str,
    main_cat_id: i64,
    cat_ids: &[i64],
    ent_ids: &[i64],
) -> Result<(), DbError> {
    let mut desired_cats = cat_ids.to_vec();
    if !desired_cats.contains(&main_cat_id) {
        desired_cats.push(main_cat_id);
    }

    for (tx_type, table) in [("CashTransaction", "cash_transactions"), ("CardTransaction", "card_transactions")] {
        let q = format!("SELECT id FROM {table} WHERE subscription_id = $1 ORDER BY id ASC");
        let tx_ids: Vec<i64> = sqlx::query_scalar(&q).bind(subscription_id).fetch_all(&mut **tx).await?;
        let upd = format!("UPDATE {table} SET description = $1, updated_at = NOW() WHERE subscription_id = $2");
        sqlx::query(&upd).bind(desc).bind(subscription_id).execute(&mut **tx).await?;

        for tid in tx_ids {
            sqlx::query("DELETE FROM category_transactions WHERE transactable_type = $1 AND transactable_id = $2")
                .bind(tx_type).bind(tid).execute(&mut **tx).await?;
            for &cid in &desired_cats {
                sqlx::query("INSERT INTO category_transactions (category_id, transactable_type, transactable_id, created_at, updated_at) VALUES ($1, $2, $3, NOW(), NOW())")
                    .bind(cid).bind(tx_type).bind(tid).execute(&mut **tx).await?;
            }
            for &eid in ent_ids {
                sqlx::query("INSERT INTO entity_transactions (entity_id, transactable_type, transactable_id, is_payer, status, price, price_to_be_returned, exchanges_count, created_at, updated_at) SELECT $1, $2, $3, false, 'finished', 0, 0, 0, NOW(), NOW() WHERE NOT EXISTS(SELECT 1 FROM entity_transactions WHERE entity_id = $1 AND transactable_type = $2 AND transactable_id = $3)")
                    .bind(eid).bind(tx_type).bind(tid).execute(&mut **tx).await?;
            }
        }
    }
    refresh_subscription_totals_tx(tx, subscription_id).await
}

async fn refresh_subscription_totals_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    subscription_id: i64,
) -> Result<(), DbError> {
    sqlx::query(
        "UPDATE finance_subscriptions SET \
            price = (COALESCE((SELECT SUM(price)::int FROM cash_transactions WHERE subscription_id = $1), 0) + \
                     COALESCE((SELECT SUM(price)::int FROM card_transactions WHERE subscription_id = $1), 0)), \
            cash_transactions_count = (SELECT COUNT(*)::int FROM cash_transactions WHERE subscription_id = $1), \
            card_transactions_count = (SELECT COUNT(*)::int FROM card_transactions WHERE subscription_id = $1), \
            updated_at = NOW() \
         WHERE id = $1",
    )
    .bind(subscription_id)
    .execute(&mut **tx)
    .await
    .map(|_| ())
    .map_err(DbError::from)
}

async fn hydrate_detail_conn(conn: &mut PgConnection, row: SubscriptionRow) -> Result<SubscriptionDetail, DbError> {
    let category_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT category_id FROM category_transactions WHERE transactable_type = 'Subscription' AND transactable_id = $1 ORDER BY id ASC",
    )
    .bind(row.id)
    .fetch_all(&mut *conn)
    .await?;
    let entity_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT entity_id FROM entity_transactions WHERE transactable_type = 'Subscription' AND transactable_id = $1 ORDER BY id ASC",
    )
    .bind(row.id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(SubscriptionDetail {
        row,
        category_ids,
        entity_ids,
    })
}

fn append_comment(current: Option<&str>, original_desc: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    if let Some(c) = current.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(c);
    }
    let orig = original_desc.trim();
    if !orig.is_empty() && !parts.contains(&orig) {
        parts.push(orig);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n"))
    }
}

async fn begin_sub_op(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor_id: i64,
    context_id: i64,
    action: &str,
    sub_id: i64,
) -> Result<Uuid, DbError> {
    let op = begin_audit_operation_tx(
        tx,
        BeginAuditOperationInput {
            actor_id: Some(actor_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::Api,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({ "action": action, "subscription_id": sub_id }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;
    Ok(op.id)
}

async fn record_sub_version(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item_id: i64,
    event: AuditEventKind,
    owner_id: i64,
    context_id: i64,
    operation_id: Uuid,
    object: serde_json::Value,
) -> Result<(), DbError> {
    record_audit_version_tx(
        tx,
        RecordAuditVersionInput {
            item_type: "Subscription".to_owned(),
            item_subtype: None,
            item_id,
            event,
            whodunnit: Some(owner_id.to_string()),
            object: Some(object),
            object_changes: None,
            operation_id,
            owner_id,
            context_id: Some(context_id),
            mutation_source: MutationSource::Api,
            metadata: json!({}),
        },
    )
    .await?
    .map(|_| ())
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit snapshot overflow",
    })
}
