use std::collections::BTreeSet;

use finance_domain::{
    AuditEventKind, AuditSource, Cents, FriendNotificationIntent, LineItemKind, LineItemPlanRule,
    LineItemRuleError, MutationSource, TextColourMode, assess_contrast, validate_line_item_set,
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
use crate::repos::exchanges::{
    ExchangeError, ExchangeItemInput, UpsertEntityTransactionInput,
    delete_entity_transaction_by_id_tx, upsert_entity_transaction_in_tx,
};
use crate::types::cents_to_pg;

#[derive(Debug, Clone, FromRow)]
pub struct LineItemRow {
    pub id: i64,
    pub transactable_type: String,
    pub transactable_id: i64,
    pub description: String,
    pub price: i32,
    pub comment: Option<String>,
    pub item_kind: String,
    pub friend_notification_intent: Option<String>,
    pub category_id: Option<i64>,
    pub category_name: Option<String>,
    pub category_colour: Option<String>,
    pub category_text_colour_mode: Option<String>,
    pub category_text_colour: Option<String>,
    pub category_built_in: Option<bool>,
    pub entity_id: Option<i64>,
    pub entity_name: Option<String>,
    pub entity_avatar_name: Option<String>,
    pub entity_avatar_attachment_id: Option<i64>,
}

impl LineItemRow {
    #[must_use]
    pub fn resolved_category_text_colour(&self) -> Option<String> {
        let colour = self.category_colour.as_deref()?;
        let mode = self
            .category_text_colour_mode
            .as_deref()
            .and_then(TextColourMode::parse)
            .unwrap_or(TextColourMode::Automatic);
        Some(
            assess_contrast(colour, mode, self.category_text_colour.as_deref())
                .map_or_else(|_| "#ffffff".to_owned(), |a| a.foreground),
        )
    }
}

#[derive(Debug, Clone)]
pub struct LineItemInput {
    pub description: String,
    pub item_kind: LineItemKind,
    pub price: Cents,
    pub comment: Option<String>,
    pub category_id: Option<i64>,
    pub entity_id: Option<i64>,
    pub friend_notification_intent: Option<FriendNotificationIntent>,
    pub price_to_be_returned: Option<Cents>,
    pub exchanges: Vec<ExchangeItemInput>,
    pub historical_correction_confirmation: bool,
}

#[derive(Debug, Clone)]
pub struct ReplaceLineItemsInput {
    pub transactable_type: String,
    pub transactable_id: i64,
    pub items: Vec<LineItemInput>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LineItemError {
    #[error("transactable_type must be CashTransaction or CardTransaction")]
    InvalidTransactableType,
    #[error("parent transaction was not found")]
    ParentNotFound,
    #[error("line item description cannot be empty")]
    EmptyDescription,
    #[error("only one discount line item is allowed per transaction")]
    OnlyOneDiscount,
    #[error("discount line items are only allowed on expense transactions")]
    DiscountExpenseOnly,
    #[error("discount price must be zero or positive")]
    DiscountPriceMustBeNonNegative,
    #[error("discount line items cannot be assigned an entity")]
    DiscountEntityForbidden,
    #[error("product price sign must match the parent transaction")]
    ProductPriceSignMismatch,
    #[error("sum of line items must equal the parent transaction price")]
    LineItemsSumMismatch,
    #[error("product line items must use a leaf category")]
    MustBeLeafCategory,
    #[error("DISCOUNT category is reserved for discount line items")]
    DiscountCategoryReserved,
    #[error("discount line items require the built-in DISCOUNT category")]
    DiscountCategoryRequired,
    #[error("category was not found for user")]
    CategoryNotFound,
    #[error("entity was not found for user")]
    EntityNotFound,
    #[error("friend_notification_intent is required for friend EXCHANGE cash line items")]
    FriendNotificationIntentRequired,
    #[error("card-bound exchanges require a credit card transaction")]
    CardBoundRequiresCreditCard,
    #[error("exchange schedule sum must match price_to_be_returned")]
    ExchangeScheduleMismatch,
    #[error("paid projection history locks this line item change")]
    PaidProjectionLocked,
}

fn map_rule_err(err: LineItemRuleError) -> LineItemError {
    match err {
        LineItemRuleError::EmptyDescription => LineItemError::EmptyDescription,
        LineItemRuleError::OnlyOneDiscount => LineItemError::OnlyOneDiscount,
        LineItemRuleError::DiscountExpenseOnly => LineItemError::DiscountExpenseOnly,
        LineItemRuleError::DiscountPriceMustBeNonNegative => {
            LineItemError::DiscountPriceMustBeNonNegative
        }
        LineItemRuleError::DiscountEntityForbidden => LineItemError::DiscountEntityForbidden,
        LineItemRuleError::ProductPriceSignMismatch => LineItemError::ProductPriceSignMismatch,
        LineItemRuleError::LineItemsSumMismatch => LineItemError::LineItemsSumMismatch,
    }
}

pub async fn list_line_items_for_tx(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    transactable_type: &str,
    transactable_id: i64,
) -> Result<Result<Vec<LineItemRow>, LineItemError>, DbError> {
    if !matches!(transactable_type, "CashTransaction" | "CardTransaction") {
        return Ok(Err(LineItemError::InvalidTransactableType));
    }
    let mut conn = pool.acquire().await?;
    if fetch_parent_price_conn(&mut conn, user_id, context_id, transactable_type, transactable_id, false)
        .await?
        .is_none()
    {
        return Ok(Err(LineItemError::ParentNotFound));
    }
    let rows = fetch_line_items_conn(&mut conn, transactable_type, transactable_id).await?;
    Ok(Ok(rows))
}

pub async fn replace_line_items_for_tx(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: ReplaceLineItemsInput,
) -> Result<Result<Vec<LineItemRow>, LineItemError>, DbError> {
    if !matches!(input.transactable_type.as_str(), "CashTransaction" | "CardTransaction") {
        return Ok(Err(LineItemError::InvalidTransactableType));
    }

    let mut tx = pool.begin().await?;
    let Some(parent_price) = fetch_parent_price_conn(
        &mut tx,
        user_id,
        context_id,
        &input.transactable_type,
        input.transactable_id,
        true,
    )
    .await?
    else {
        return Ok(Err(LineItemError::ParentNotFound));
    };

    let rules: Vec<LineItemPlanRule<'_>> = input
        .items
        .iter()
        .map(|i| LineItemPlanRule {
            description: &i.description,
            item_kind: i.item_kind,
            price_cents: i.price.as_i64(),
            has_entity: i.entity_id.is_some(),
        })
        .collect();
    if let Err(rule_err) = validate_line_item_set(i64::from(parent_price), &rules) {
        return Ok(Err(map_rule_err(rule_err)));
    }

    let resolved = match resolve_item_allocations_tx(&mut tx, user_id, &input.transactable_type, &input.items).await? {
        Ok(list) => list,
        Err(e) => return Ok(Err(e)),
    };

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
            metadata: json!({
                "action": "replace_line_items",
                "transactable_type": input.transactable_type,
                "transactable_id": input.transactable_id,
                "count": input.items.len(),
            }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    let (before_cats, before_ents) =
        crate::repos::cash_transactions::collect_tx_allocation_ids_tx(
            &mut tx,
            &input.transactable_type,
            input.transactable_id,
        )
        .await?;
    let mut touched_cats = match execute_replace_line_items_tx(&mut tx, user_id, context_id, &input, &resolved, op.id).await? {
        Ok(cats) => cats,
        Err(e) => return Ok(Err(e)),
    };
    touched_cats.extend(before_cats);
    let mut touched_ents = before_ents;
    for alloc in &resolved {
        if let Some(eid) = alloc.entity_id {
            touched_ents.push(eid);
        }
    }
    crate::repos::cash_transactions::sync_category_and_entity_rollups_tx(
        &mut tx,
        user_id,
        &touched_cats,
        &touched_ents,
    )
    .await?;
    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;

    let mut conn = pool.acquire().await?;
    let rows = fetch_line_items_conn(&mut conn, &input.transactable_type, input.transactable_id).await?;
    Ok(Ok(rows))
}

struct ResolvedAllocation {
    category_id: Option<i64>,
    entity_id: Option<i64>,
    price_i32: i32,
}

fn map_exchange_err(err: ExchangeError) -> LineItemError {
    match err {
        ExchangeError::PaidProjectionLocked => LineItemError::PaidProjectionLocked,
        ExchangeError::CardBoundRequiresCreditCard => LineItemError::CardBoundRequiresCreditCard,
        ExchangeError::ExchangeScheduleMismatch => LineItemError::ExchangeScheduleMismatch,
        ExchangeError::EntityNotFound => LineItemError::EntityNotFound,
        ExchangeError::DiscountEntityForbidden => LineItemError::DiscountEntityForbidden,
        _ => LineItemError::InvalidTransactableType,
    }
}

async fn resolve_item_allocations_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    transactable_type: &str,
    items: &[LineItemInput],
) -> Result<Result<Vec<ResolvedAllocation>, LineItemError>, DbError> {
    let mut resolved = Vec::with_capacity(items.len());
    for item in items {
        let Ok(price_i32) = cents_to_pg(item.price) else {
            return Ok(Err(LineItemError::LineItemsSumMismatch));
        };

        let mut has_friendship = false;
        if let Some(eid) = item.entity_id {
            let ent_info: Option<Option<i64>> = sqlx::query_scalar(
                "SELECT friendship_id FROM entities WHERE id = $1 AND user_id = $2 LIMIT 1",
            )
            .bind(eid)
            .bind(user_id)
            .fetch_optional(&mut **tx)
            .await?;
            let Some(fid_opt) = ent_info else {
                return Ok(Err(LineItemError::EntityNotFound));
            };
            has_friendship = fid_opt.is_some();
        }

        let resolved_cat_id = match item.item_kind {
            LineItemKind::Discount => match resolve_discount_cat_tx(tx, user_id, item.category_id).await? {
                Ok(cid) => Some(cid),
                Err(e) => return Ok(Err(e)),
            },
            LineItemKind::Product => match resolve_product_cat_tx(tx, user_id, item.category_id).await? {
                Ok(opt) => opt,
                Err(e) => return Ok(Err(e)),
            },
        };

        if transactable_type == "CashTransaction"
            && has_friendship
            && let Some(cid) = resolved_cat_id
        {
            let cat_name: Option<String> = sqlx::query_scalar("SELECT category_name FROM categories WHERE id = $1")
                .bind(cid)
                .fetch_optional(&mut **tx)
                .await?;
            if cat_name.as_deref() == Some("EXCHANGE")
                && !item.exchanges.is_empty()
                && item.friend_notification_intent.is_none()
            {
                return Ok(Err(LineItemError::FriendNotificationIntentRequired));
            }
        }

        resolved.push(ResolvedAllocation {
            category_id: resolved_cat_id,
            entity_id: item.entity_id,
            price_i32,
        });
    }
    Ok(Ok(resolved))
}

async fn resolve_discount_cat_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    requested_cat_id: Option<i64>,
) -> Result<Result<i64, LineItemError>, DbError> {
    let discount_id = ensure_discount_category_tx(tx, user_id).await?;
    if let Some(cid) = requested_cat_id
        && cid != discount_id
    {
        return Ok(Err(LineItemError::DiscountCategoryRequired));
    }
    Ok(Ok(discount_id))
}

async fn resolve_product_cat_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    requested_cat_id: Option<i64>,
) -> Result<Result<Option<i64>, LineItemError>, DbError> {
    let Some(cid) = requested_cat_id else {
        return Ok(Ok(None));
    };
    let cat: Option<(String, bool)> = sqlx::query_as(
        "SELECT category_name, built_in FROM categories WHERE id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind(cid)
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((name, built_in)) = cat else {
        return Ok(Err(LineItemError::CategoryNotFound));
    };
    if built_in && name == "DISCOUNT" {
        return Ok(Err(LineItemError::DiscountCategoryReserved));
    }
    let has_children: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM categories WHERE parent_category_id = $1)",
    )
    .bind(cid)
    .fetch_one(&mut **tx)
    .await?;
    if has_children {
        return Ok(Err(LineItemError::MustBeLeafCategory));
    }
    Ok(Ok(Some(cid)))
}

async fn clear_previous_line_items_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    op_id: Uuid,
    input: &ReplaceLineItemsInput,
) -> Result<Result<BTreeSet<i64>, LineItemError>, DbError> {
    let mut touched_cats = BTreeSet::new();
    let existing_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM line_items WHERE transactable_type = $1 AND transactable_id = $2 ORDER BY id ASC",
    )
    .bind(&input.transactable_type)
    .bind(input.transactable_id)
    .fetch_all(&mut **tx)
    .await?;

    if !existing_ids.is_empty() {
        let et_ids: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM entity_transactions WHERE transactable_type = 'LineItem' AND transactable_id = ANY($1) ORDER BY id ASC",
        )
        .bind(&existing_ids)
        .fetch_all(&mut **tx)
        .await?;
        let confirm = input
            .items
            .iter()
            .any(|i| i.historical_correction_confirmation);
        for et_id in et_ids {
            if let Err(err) = delete_entity_transaction_by_id_tx(
                tx, user_id, context_id, op_id, et_id, confirm,
            )
            .await?
            {
                return Ok(Err(map_exchange_err(err)));
            }
        }

        let prev_cats: Vec<i64> = sqlx::query_scalar(
            "DELETE FROM category_transactions WHERE transactable_type = 'LineItem' AND transactable_id = ANY($1) RETURNING category_id",
        )
        .bind(&existing_ids)
        .fetch_all(&mut **tx)
        .await?;
        touched_cats.extend(prev_cats);

        sqlx::query("DELETE FROM line_items WHERE id = ANY($1)")
            .bind(&existing_ids)
            .execute(&mut **tx)
            .await?;
    }

    if !input.items.is_empty() {
        let cleared_parent_cats: Vec<i64> = sqlx::query_scalar(
            "DELETE FROM category_transactions WHERE transactable_type = $1 AND transactable_id = $2 RETURNING category_id",
        )
        .bind(&input.transactable_type)
        .bind(input.transactable_id)
        .fetch_all(&mut **tx)
        .await?;
        touched_cats.extend(cleared_parent_cats);
    }

    Ok(Ok(touched_cats))
}

async fn execute_replace_line_items_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    input: &ReplaceLineItemsInput,
    resolved: &[ResolvedAllocation],
    op_id: Uuid,
) -> Result<Result<Vec<i64>, LineItemError>, DbError> {
    let mut touched_cats = match clear_previous_line_items_tx(tx, user_id, context_id, op_id, input).await? {
        Ok(set) => set,
        Err(e) => return Ok(Err(e)),
    };

    for (item, alloc) in input.items.iter().zip(resolved.iter()) {
        let intent_str = item.friend_notification_intent.map(FriendNotificationIntent::as_str);
        let new_id: i64 = sqlx::query_scalar(
            "INSERT INTO line_items \
                (transactable_type, transactable_id, description, price, comment, item_kind, friend_notification_intent, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, NOW(), NOW()) RETURNING id",
        )
        .bind(&input.transactable_type)
        .bind(input.transactable_id)
        .bind(item.description.trim())
        .bind(alloc.price_i32)
        .bind(item.comment.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .bind(item.item_kind.as_str())
        .bind(intent_str)
        .fetch_one(&mut **tx)
        .await?;

        if let Some(cid) = alloc.category_id {
            touched_cats.insert(cid);
            sqlx::query(
                "INSERT INTO category_transactions (category_id, transactable_type, transactable_id, created_at, updated_at) \
                 VALUES ($1, 'LineItem', $2, NOW(), NOW())",
            )
            .bind(cid)
            .bind(new_id)
            .execute(&mut **tx)
            .await?;
        }
        if let Some(eid) = alloc.entity_id {
            let return_price = item
                .price_to_be_returned
                .unwrap_or_else(|| Cents::new(-item.price.as_i64()));
            if let Err(err) = upsert_entity_transaction_in_tx(
                tx,
                user_id,
                context_id,
                op_id,
                UpsertEntityTransactionInput {
                    transactable_type: "LineItem".to_owned(),
                    transactable_id: new_id,
                    entity_id: eid,
                    price: item.price,
                    price_to_be_returned: return_price,
                    exchanges: item.exchanges.clone(),
                    historical_correction_confirmation: item.historical_correction_confirmation,
                    friend_notification_intent: None,
                },
            )
            .await?
            {
                return Ok(Err(map_exchange_err(err)));
            }
        }

        record_audit_version_tx(
            tx,
            RecordAuditVersionInput {
                item_type: "LineItem".to_owned(),
                item_subtype: Some(item.item_kind.as_str().to_owned()),
                item_id: new_id,
                event: AuditEventKind::Create,
                whodunnit: Some(user_id.to_string()),
                object: Some(json!({
                    "id": new_id,
                    "transactable_type": input.transactable_type,
                    "transactable_id": input.transactable_id,
                    "description": item.description.trim(),
                    "price": alloc.price_i32,
                    "item_kind": item.item_kind.as_str(),
                    "friend_notification_intent": intent_str,
                })),
                object_changes: None,
                operation_id: op_id,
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
    }

    Ok(Ok(touched_cats.into_iter().collect()))
}

async fn ensure_discount_category_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
) -> Result<i64, DbError> {
    if let Some(cid) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM categories WHERE user_id = $1 AND category_name = 'DISCOUNT' AND parent_category_id IS NULL LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(cid);
    }

    sqlx::query_scalar(
        "INSERT INTO categories \
            (user_id, category_name, built_in, active, colour, text_colour_mode, created_at, updated_at) \
         VALUES ($1, 'DISCOUNT', true, true, '#10b981', 'automatic', NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::from)
}

pub(crate) async fn refresh_category_rollup_stats_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    category_ids: &[i64],
) -> Result<(), DbError> {
    for &cid in category_ids {
        sqlx::query(
            "UPDATE categories c SET \
                cash_transactions_count = (\
                    (SELECT COUNT(*)::int FROM category_transactions ct WHERE ct.category_id = c.id AND ct.transactable_type = 'CashTransaction') + \
                    (SELECT COUNT(DISTINCT li.transactable_id)::int FROM category_transactions ct JOIN line_items li ON li.id = ct.transactable_id WHERE ct.category_id = c.id AND ct.transactable_type = 'LineItem' AND li.transactable_type = 'CashTransaction')\
                ), \
                cash_transactions_total = (\
                    COALESCE((SELECT SUM(x.price)::int FROM category_transactions ct JOIN cash_transactions x ON x.id = ct.transactable_id WHERE ct.category_id = c.id AND ct.transactable_type = 'CashTransaction'), 0) + \
                    COALESCE((SELECT SUM(li.price)::int FROM category_transactions ct JOIN line_items li ON li.id = ct.transactable_id WHERE ct.category_id = c.id AND ct.transactable_type = 'LineItem' AND li.transactable_type = 'CashTransaction'), 0)\
                ), \
                card_transactions_count = (\
                    (SELECT COUNT(*)::int FROM category_transactions ct WHERE ct.category_id = c.id AND ct.transactable_type = 'CardTransaction') + \
                    (SELECT COUNT(DISTINCT li.transactable_id)::int FROM category_transactions ct JOIN line_items li ON li.id = ct.transactable_id WHERE ct.category_id = c.id AND ct.transactable_type = 'LineItem' AND li.transactable_type = 'CardTransaction')\
                ), \
                card_transactions_total = (\
                    COALESCE((SELECT SUM(x.price)::int FROM category_transactions ct JOIN card_transactions x ON x.id = ct.transactable_id WHERE ct.category_id = c.id AND ct.transactable_type = 'CardTransaction'), 0) + \
                    COALESCE((SELECT SUM(li.price)::int FROM category_transactions ct JOIN line_items li ON li.id = ct.transactable_id WHERE ct.category_id = c.id AND ct.transactable_type = 'LineItem' AND li.transactable_type = 'CardTransaction'), 0)\
                ), \
                updated_at = NOW() \
             WHERE c.id = $1",
        )
        .bind(cid)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn fetch_parent_price_conn(
    conn: &mut PgConnection,
    user_id: i64,
    context_id: i64,
    transactable_type: &str,
    transactable_id: i64,
    for_update: bool,
) -> Result<Option<i32>, DbError> {
    let lock = if for_update { " FOR UPDATE" } else { "" };
    let sql = match transactable_type {
        "CashTransaction" => {
            format!("SELECT price FROM cash_transactions WHERE id = $1 AND user_id = $2 AND context_id = $3{lock}")
        }
        "CardTransaction" => {
            format!("SELECT price FROM card_transactions WHERE id = $1 AND user_id = $2 AND context_id = $3{lock}")
        }
        _ => return Ok(None),
    };
    sqlx::query_scalar::<_, i32>(&sql)
        .bind(transactable_id)
        .bind(user_id)
        .bind(context_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(DbError::from)
}

async fn fetch_line_items_conn(
    conn: &mut PgConnection,
    transactable_type: &str,
    transactable_id: i64,
) -> Result<Vec<LineItemRow>, DbError> {
    sqlx::query_as::<_, LineItemRow>(
        "SELECT li.id, li.transactable_type, li.transactable_id, li.description, li.price, \
                li.comment, li.item_kind, li.friend_notification_intent, \
                cat.id AS category_id, cat.category_name AS category_name, \
                cat.colour AS category_colour, cat.text_colour_mode AS category_text_colour_mode, \
                cat.text_colour AS category_text_colour, cat.built_in AS category_built_in, \
                ent.id AS entity_id, ent.entity_name AS entity_name, \
                ent.avatar_name AS entity_avatar_name, \
                ent.avatar_attachment_id AS entity_avatar_attachment_id \
         FROM line_items li \
         LEFT JOIN LATERAL ( \
             SELECT c.id, c.category_name, c.colour, c.text_colour_mode, c.text_colour, c.built_in \
             FROM category_transactions ct \
             JOIN categories c ON c.id = ct.category_id \
             WHERE ct.transactable_type = 'LineItem' AND ct.transactable_id = li.id \
             ORDER BY ct.id ASC LIMIT 1 \
         ) cat ON true \
         LEFT JOIN LATERAL ( \
             SELECT e.id, e.entity_name, e.avatar_name, \
                    COALESCE( \
                      (SELECT asa.id FROM active_storage_attachments asa \
                       WHERE asa.record_type = 'Entity' AND asa.record_id = e.id AND asa.name = 'avatar' \
                       ORDER BY asa.id DESC LIMIT 1), \
                      CASE WHEN e.avatar_name = 'default' AND e.friendship_id IS NOT NULL THEN \
                        (SELECT asa.id FROM friendships f \
                         INNER JOIN user_profiles up \
                           ON up.user_id = CASE WHEN f.user_id = e.user_id THEN f.friend_id ELSE f.user_id END \
                         INNER JOIN active_storage_attachments asa \
                           ON asa.record_type = 'UserProfile' AND asa.record_id = up.id AND asa.name = 'avatar' \
                         WHERE f.id = e.friendship_id AND f.state = 'accepted' \
                         ORDER BY asa.id DESC LIMIT 1) \
                      END \
                    ) AS avatar_attachment_id \
             FROM entity_transactions et \
             JOIN entities e ON e.id = et.entity_id \
             WHERE et.transactable_type = 'LineItem' AND et.transactable_id = li.id \
             ORDER BY et.id ASC LIMIT 1 \
         ) ent ON true \
         WHERE li.transactable_type = $1 AND li.transactable_id = $2 \
         ORDER BY li.id ASC",
    )
    .bind(transactable_type)
    .bind(transactable_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(DbError::from)
}
