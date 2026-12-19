use finance_domain::AuditEventKind;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::audits::{SimpleAuditEntry, record_simple_audit_tx};
use crate::repos::identity::{
    ContextRecord, find_active_context_by_id, find_main_context_by_user_id,
    find_preference_by_user_id,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMutationError {
    DuplicateName,
    SourceNotFound,
    MainContextForbidden,
    ArchiveRequired,
    HasDerivedContexts,
    HasDependentRecords,
    ContextArchived,
}

#[must_use]
pub fn validate_context_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 255 {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

pub async fn list_contexts_for_user(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<ContextRecord>, DbError> {
    let rows = sqlx::query_as::<_, ContextRecord>(
        "SELECT id, user_id, source_context_id, name, description, main, \
                cloned_at, archived_at, scenario_key \
         FROM contexts \
         WHERE user_id = $1 \
         ORDER BY main DESC, created_at ASC, id ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn find_owned_context(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<ContextRecord>, DbError> {
    let row = sqlx::query_as::<_, ContextRecord>(
        "SELECT id, user_id, source_context_id, name, description, main, \
                cloned_at, archived_at, scenario_key \
         FROM contexts \
         WHERE id = $1 AND user_id = $2 \
         LIMIT 1",
    )
    .bind(context_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(row)
}

pub async fn resolve_active_context(
    pool: &PgPool,
    user_id: i64,
    explicit_context_id: Option<i64>,
    token_context_id: Option<i64>,
) -> Result<Option<ContextRecord>, DbError> {
    if let Some(cid) = explicit_context_id {
        return find_owned_context(pool, user_id, cid).await;
    }

    if let Some(cid) = token_context_id
        && let Some(ctx) = find_active_context_by_id(pool, user_id, cid).await?
    {
        return Ok(Some(ctx));
    }

    if let Some(pref) = find_preference_by_user_id(pool, user_id).await?
        && let Some(pref_cid) = pref.active_context_id
        && let Some(ctx) = find_active_context_by_id(pool, user_id, i64::from(pref_cid)).await?
    {
        return Ok(Some(ctx));
    }

    find_main_context_by_user_id(pool, user_id).await
}

pub async fn create_derived_context(
    pool: &PgPool,
    user_id: i64,
    name: &str,
    description: Option<&str>,
    source_context_id: Option<i64>,
) -> Result<Result<ContextRecord, ContextMutationError>, DbError> {
    if let Some(source_id) = source_context_id
        && find_owned_context(pool, user_id, source_id).await?.is_none()
    {
        return Ok(Err(ContextMutationError::SourceNotFound));
    }

    let existing_name: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM contexts WHERE user_id = $1 AND name = $2 LIMIT 1",
    )
    .bind(user_id)
    .bind(name)
    .fetch_optional(pool)
    .await?;

    if existing_name.is_some() {
        return Ok(Err(ContextMutationError::DuplicateName));
    }

    let scenario_key = Uuid::new_v4().to_string();
    let cloned_at_now = source_context_id.is_some();

    let mut tx = pool.begin().await?;

    let created = sqlx::query_as::<_, ContextRecord>(
        "INSERT INTO contexts \
            (user_id, source_context_id, name, description, main, cloned_at, scenario_key, created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, false, CASE WHEN $5 THEN NOW() ELSE NULL END, $6, NOW(), NOW()) \
         RETURNING id, user_id, source_context_id, name, description, main, cloned_at, archived_at, scenario_key",
    )
    .bind(user_id)
    .bind(source_context_id)
    .bind(name)
    .bind(description)
    .bind(cloned_at_now)
    .bind(scenario_key)
    .fetch_one(&mut *tx)
    .await;

    let record = match created {
        Ok(record) => record,
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            return Ok(Err(ContextMutationError::DuplicateName));
        }
        Err(err) => return Err(DbError::Sqlx(err)),
    };

    if let Some(src_id) = source_context_id {
        clone_core_tables_tx(&mut tx, src_id, record.id).await?;
        clone_tx_and_investments_tx(&mut tx, src_id, record.id).await?;
        clone_installments_and_items_tx(&mut tx, src_id).await?;
        clone_allocations_and_exchanges_tx(&mut tx, src_id, record.id).await?;
    }

    record_simple_audit_tx(
        &mut tx,
        SimpleAuditEntry {
            user_id,
            context_id: Some(record.id),
            action: "create_context",
            item_type: "Context",
            item_id: record.id,
            event: AuditEventKind::Create,
            object: Some(json!({ "id": record.id, "name": record.name })),
            object_changes: Some(json!({ "name": [null, record.name] })),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(record))
}

async fn clone_core_tables_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    source_context_id: i64,
    target_context_id: i64,
) -> Result<(), DbError> {
    let stmts = [
        "CREATE TEMP TABLE _clone_ref_map (old_id bigint PRIMARY KEY, new_id bigint NOT NULL) ON COMMIT DROP",
        "CREATE TEMP TABLE _clone_budget_map (old_id bigint PRIMARY KEY, new_id bigint NOT NULL) ON COMMIT DROP",
        "CREATE TEMP TABLE _clone_sub_map (old_id bigint PRIMARY KEY, new_id bigint NOT NULL) ON COMMIT DROP",
        "CREATE TEMP TABLE _clone_cash_tx_map (old_id bigint PRIMARY KEY, new_id bigint NOT NULL) ON COMMIT DROP",
        "CREATE TEMP TABLE _clone_card_tx_map (old_id bigint PRIMARY KEY, new_id bigint NOT NULL) ON COMMIT DROP",
        "CREATE TEMP TABLE _clone_inv_map (old_id bigint PRIMARY KEY, new_id bigint NOT NULL) ON COMMIT DROP",
    ];
    for stmt in stmts {
        sqlx::query(stmt).execute(&mut **tx).await?;
    }

    sqlx::query(
        "INSERT INTO _clone_ref_map (old_id, new_id) \
         SELECT id, nextval(pg_get_serial_sequence('public.references', 'id')) FROM \"references\" WHERE context_id = $1",
    )
    .bind(source_context_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO \"references\" (id, user_card_id, month, year, reference_closing_date, reference_date, created_at, updated_at, context_id) \
         SELECT m.new_id, r.user_card_id, r.month, r.year, r.reference_closing_date, r.reference_date, r.created_at, r.updated_at, $1 \
         FROM \"references\" r JOIN _clone_ref_map m ON m.old_id = r.id",
    )
    .bind(target_context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO _clone_budget_map (old_id, new_id) \
         SELECT id, nextval(pg_get_serial_sequence('public.budgets', 'id')) FROM budgets WHERE context_id = $1",
    )
    .bind(source_context_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO budgets (id, order_id, description, month, year, value, starting_value, remaining_value, balance, inclusive, active, user_id, created_at, updated_at, first_installment_only, context_id) \
         SELECT m.new_id, b.order_id, b.description, b.month, b.year, b.value, b.starting_value, b.remaining_value, b.balance, b.inclusive, b.active, b.user_id, b.created_at, b.updated_at, b.first_installment_only, $1 \
         FROM budgets b JOIN _clone_budget_map m ON m.old_id = b.id",
    )
    .bind(target_context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO _clone_sub_map (old_id, new_id) \
         SELECT id, nextval(pg_get_serial_sequence('public.finance_subscriptions', 'id')) FROM finance_subscriptions WHERE context_id = $1",
    )
    .bind(source_context_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO finance_subscriptions (id, user_id, description, price, comment, status, created_at, updated_at, cash_transactions_count, card_transactions_count, context_id, subscription_kind, main_category_id) \
         SELECT m.new_id, s.user_id, s.description, s.price, s.comment, s.status, s.created_at, s.updated_at, s.cash_transactions_count, s.card_transactions_count, $1, s.subscription_kind, s.main_category_id \
         FROM finance_subscriptions s JOIN _clone_sub_map m ON m.old_id = s.id",
    )
    .bind(target_context_id)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

async fn clone_tx_and_investments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    source_context_id: i64,
    target_context_id: i64,
) -> Result<(), DbError> {

    sqlx::query(
        "INSERT INTO _clone_cash_tx_map (old_id, new_id) \
         SELECT id, nextval(pg_get_serial_sequence('public.cash_transactions', 'id')) FROM cash_transactions WHERE context_id = $1",
    )
    .bind(source_context_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO cash_transactions (id, description, comment, date, month, year, starting_price, price, paid, imported, cash_transaction_type, cash_installments_count, user_id, user_card_id, user_bank_account_id, created_at, updated_at, reference_transactable_type, reference_transactable_id, investment_type_id, subscription_id, context_id, friend_notification_intent) \
         SELECT m.new_id, ct.description, ct.comment, ct.date, ct.month, ct.year, ct.starting_price, ct.price, ct.paid, ct.imported, ct.cash_transaction_type, ct.cash_installments_count, ct.user_id, ct.user_card_id, ct.user_bank_account_id, ct.created_at, ct.updated_at, NULL, NULL, ct.investment_type_id, sm.new_id, $1, ct.friend_notification_intent \
         FROM cash_transactions ct JOIN _clone_cash_tx_map m ON m.old_id = ct.id LEFT JOIN _clone_sub_map sm ON sm.old_id = ct.subscription_id",
    )
    .bind(target_context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO _clone_card_tx_map (old_id, new_id) \
         SELECT id, nextval(pg_get_serial_sequence('public.card_transactions', 'id')) FROM card_transactions WHERE context_id = $1",
    )
    .bind(source_context_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO card_transactions (id, description, comment, date, month, year, starting_price, price, paid, imported, card_installments_count, user_id, user_card_id, advance_cash_transaction_id, created_at, updated_at, reference_transactable_type, reference_transactable_id, subscription_id, context_id) \
         SELECT m.new_id, ct.description, ct.comment, ct.date, ct.month, ct.year, ct.starting_price, ct.price, ct.paid, ct.imported, ct.card_installments_count, ct.user_id, ct.user_card_id, adv.new_id, ct.created_at, ct.updated_at, NULL, NULL, sm.new_id, $1 \
         FROM card_transactions ct JOIN _clone_card_tx_map m ON m.old_id = ct.id LEFT JOIN _clone_sub_map sm ON sm.old_id = ct.subscription_id LEFT JOIN _clone_cash_tx_map adv ON adv.old_id = ct.advance_cash_transaction_id",
    )
    .bind(target_context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO piggy_banks (source_cash_transaction_id, return_cash_transaction_id, return_date, return_price, created_at, updated_at, iof_exempt_on) \
         SELECT src.new_id, ret.new_id, pb.return_date, pb.return_price, pb.created_at, pb.updated_at, pb.iof_exempt_on \
         FROM piggy_banks pb JOIN _clone_cash_tx_map src ON src.old_id = pb.source_cash_transaction_id LEFT JOIN _clone_cash_tx_map ret ON ret.old_id = pb.return_cash_transaction_id",
    )
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO _clone_inv_map (old_id, new_id) \
         SELECT id, nextval(pg_get_serial_sequence('public.investments', 'id')) FROM investments WHERE context_id = $1",
    )
    .bind(source_context_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO investments (id, description, date, month, year, price, user_id, user_bank_account_id, cash_transaction_id, created_at, updated_at, investment_type_id, context_id, piggy_bank_return_cash_transaction_id) \
         SELECT m.new_id, i.description, i.date, i.month, i.year, i.price, i.user_id, i.user_bank_account_id, ctm.new_id, i.created_at, i.updated_at, i.investment_type_id, $1, ret.new_id \
         FROM investments i JOIN _clone_inv_map m ON m.old_id = i.id LEFT JOIN _clone_cash_tx_map ctm ON ctm.old_id = i.cash_transaction_id LEFT JOIN _clone_cash_tx_map ret ON ret.old_id = i.piggy_bank_return_cash_transaction_id",
    )
    .bind(target_context_id)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

async fn clone_installments_and_items_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    _source_context_id: i64,
) -> Result<(), DbError> {
    sqlx::query("CREATE TEMP TABLE _clone_li_map (old_id bigint PRIMARY KEY, new_id bigint NOT NULL) ON COMMIT DROP")
        .execute(&mut **tx)
        .await?;
    sqlx::query("CREATE TEMP TABLE _clone_et_map (old_id bigint PRIMARY KEY, new_id bigint NOT NULL) ON COMMIT DROP")
        .execute(&mut **tx)
        .await?;

    sqlx::query(
        "INSERT INTO budget_categories (budget_id, category_id, created_at, updated_at) \
         SELECT m.new_id, bc.category_id, bc.created_at, bc.updated_at FROM budget_categories bc JOIN _clone_budget_map m ON m.old_id = bc.budget_id",
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO budget_entities (budget_id, entity_id, created_at, updated_at) \
         SELECT m.new_id, be.entity_id, be.created_at, be.updated_at FROM budget_entities be JOIN _clone_budget_map m ON m.old_id = be.budget_id",
    )
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO installments (order_id, number, date, month, year, starting_price, price, balance, paid, installment_type, card_installments_count, cash_installments_count, card_transaction_id, cash_transaction_id, created_at, updated_at) \
         SELECT i.order_id, i.number, i.date, i.month, i.year, i.starting_price, i.price, i.balance, i.paid, i.installment_type, i.card_installments_count, i.cash_installments_count, card_m.new_id, cash_m.new_id, i.created_at, i.updated_at \
         FROM installments i LEFT JOIN _clone_cash_tx_map cash_m ON cash_m.old_id = i.cash_transaction_id LEFT JOIN _clone_card_tx_map card_m ON card_m.old_id = i.card_transaction_id \
         WHERE (i.installment_type = 'CashInstallment' AND cash_m.new_id IS NOT NULL) OR (i.installment_type = 'CardInstallment' AND card_m.new_id IS NOT NULL)",
    )
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO _clone_li_map (old_id, new_id) \
         SELECT li.id, nextval(pg_get_serial_sequence('public.line_items', 'id')) \
         FROM line_items li \
         LEFT JOIN _clone_cash_tx_map cash_m ON li.transactable_type = 'CashTransaction' AND cash_m.old_id = li.transactable_id \
         LEFT JOIN _clone_card_tx_map card_m ON li.transactable_type = 'CardTransaction' AND card_m.old_id = li.transactable_id \
         WHERE cash_m.new_id IS NOT NULL OR card_m.new_id IS NOT NULL",
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO line_items (id, transactable_type, transactable_id, description, price, comment, created_at, updated_at, friend_notification_intent, item_kind) \
         SELECT m.new_id, li.transactable_type, COALESCE(cash_m.new_id, card_m.new_id), li.description, li.price, li.comment, li.created_at, li.updated_at, li.friend_notification_intent, li.item_kind \
         FROM line_items li JOIN _clone_li_map m ON m.old_id = li.id \
         LEFT JOIN _clone_cash_tx_map cash_m ON li.transactable_type = 'CashTransaction' AND cash_m.old_id = li.transactable_id \
         LEFT JOIN _clone_card_tx_map card_m ON li.transactable_type = 'CardTransaction' AND card_m.old_id = li.transactable_id",
    )
    .execute(&mut **tx)
    .await?;

    Ok(())
}

async fn clone_allocations_and_exchanges_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    source_context_id: i64,
    target_context_id: i64,
) -> Result<(), DbError> {

    sqlx::query(
        "INSERT INTO category_transactions (category_id, transactable_type, transactable_id, created_at, updated_at) \
         SELECT ct.category_id, ct.transactable_type, \
           CASE ct.transactable_type \
             WHEN 'Subscription' THEN (SELECT new_id FROM _clone_sub_map WHERE old_id = ct.transactable_id) \
             WHEN 'CashTransaction' THEN (SELECT new_id FROM _clone_cash_tx_map WHERE old_id = ct.transactable_id) \
             WHEN 'CardTransaction' THEN (SELECT new_id FROM _clone_card_tx_map WHERE old_id = ct.transactable_id) \
             WHEN 'Investment' THEN (SELECT new_id FROM _clone_inv_map WHERE old_id = ct.transactable_id) \
             WHEN 'LineItem' THEN (SELECT new_id FROM _clone_li_map WHERE old_id = ct.transactable_id) \
           END, ct.created_at, ct.updated_at \
         FROM category_transactions ct \
         WHERE (ct.transactable_type = 'Subscription' AND EXISTS (SELECT 1 FROM _clone_sub_map WHERE old_id = ct.transactable_id)) \
            OR (ct.transactable_type = 'CashTransaction' AND EXISTS (SELECT 1 FROM _clone_cash_tx_map WHERE old_id = ct.transactable_id)) \
            OR (ct.transactable_type = 'CardTransaction' AND EXISTS (SELECT 1 FROM _clone_card_tx_map WHERE old_id = ct.transactable_id)) \
            OR (ct.transactable_type = 'Investment' AND EXISTS (SELECT 1 FROM _clone_inv_map WHERE old_id = ct.transactable_id)) \
            OR (ct.transactable_type = 'LineItem' AND EXISTS (SELECT 1 FROM _clone_li_map WHERE old_id = ct.transactable_id))",
    )
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO _clone_et_map (old_id, new_id) \
         SELECT et.id, nextval(pg_get_serial_sequence('public.entity_transactions', 'id')) \
         FROM entity_transactions et \
         WHERE (et.transactable_type = 'Subscription' AND EXISTS (SELECT 1 FROM _clone_sub_map WHERE old_id = et.transactable_id)) \
            OR (et.transactable_type = 'CashTransaction' AND EXISTS (SELECT 1 FROM _clone_cash_tx_map WHERE old_id = et.transactable_id)) \
            OR (et.transactable_type = 'CardTransaction' AND EXISTS (SELECT 1 FROM _clone_card_tx_map WHERE old_id = et.transactable_id)) \
            OR (et.transactable_type = 'LineItem' AND EXISTS (SELECT 1 FROM _clone_li_map WHERE old_id = et.transactable_id))",
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO entity_transactions (id, is_payer, status, price, price_to_be_returned, exchanges_count, entity_id, transactable_type, transactable_id, created_at, updated_at, loan_return_percentage) \
         SELECT m.new_id, et.is_payer, et.status, et.price, et.price_to_be_returned, et.exchanges_count, et.entity_id, et.transactable_type, \
           CASE et.transactable_type \
             WHEN 'Subscription' THEN (SELECT new_id FROM _clone_sub_map WHERE old_id = et.transactable_id) \
             WHEN 'CashTransaction' THEN (SELECT new_id FROM _clone_cash_tx_map WHERE old_id = et.transactable_id) \
             WHEN 'CardTransaction' THEN (SELECT new_id FROM _clone_card_tx_map WHERE old_id = et.transactable_id) \
             WHEN 'LineItem' THEN (SELECT new_id FROM _clone_li_map WHERE old_id = et.transactable_id) \
           END, et.created_at, et.updated_at, et.loan_return_percentage \
         FROM entity_transactions et JOIN _clone_et_map m ON m.old_id = et.id",
    )
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO fiscal_document_links (user_id, context_id, access_key, transactable_type, transactable_id, created_at, updated_at) \
         SELECT l.user_id, $2, l.access_key, l.transactable_type, COALESCE(cash_m.new_id, card_m.new_id), l.created_at, l.updated_at \
         FROM fiscal_document_links l \
         LEFT JOIN _clone_cash_tx_map cash_m ON l.transactable_type = 'CashTransaction' AND cash_m.old_id = l.transactable_id \
         LEFT JOIN _clone_card_tx_map card_m ON l.transactable_type = 'CardTransaction' AND card_m.old_id = l.transactable_id \
         WHERE l.context_id = $1 AND (cash_m.new_id IS NOT NULL OR card_m.new_id IS NOT NULL)",
    )
    .bind(source_context_id)
    .bind(target_context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO active_storage_attachments (name, record_type, record_id, blob_id, created_at) \
         SELECT a.name, a.record_type, \
           CASE a.record_type \
             WHEN 'CashTransaction' THEN (SELECT new_id FROM _clone_cash_tx_map WHERE old_id = a.record_id) \
             WHEN 'CardTransaction' THEN (SELECT new_id FROM _clone_card_tx_map WHERE old_id = a.record_id) \
             WHEN 'LineItem' THEN (SELECT new_id FROM _clone_li_map WHERE old_id = a.record_id) \
           END, a.blob_id, a.created_at \
         FROM active_storage_attachments a \
         WHERE a.name = 'receipts' AND ( \
           (a.record_type = 'CashTransaction' AND EXISTS (SELECT 1 FROM _clone_cash_tx_map WHERE old_id = a.record_id)) \
           OR (a.record_type = 'CardTransaction' AND EXISTS (SELECT 1 FROM _clone_card_tx_map WHERE old_id = a.record_id)) \
           OR (a.record_type = 'LineItem' AND EXISTS (SELECT 1 FROM _clone_li_map WHERE old_id = a.record_id)) \
         )",
    )
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO exchanges (bound_type, exchange_type, number, starting_price, price, exchanges_count, entity_transaction_id, cash_transaction_id, created_at, updated_at, date, month, year) \
         SELECT e.bound_type, e.exchange_type, e.number, e.starting_price, e.price, e.exchanges_count, etm.new_id, ctm.new_id, e.created_at, e.updated_at, e.date, e.month, e.year \
         FROM exchanges e JOIN _clone_et_map etm ON etm.old_id = e.entity_transaction_id LEFT JOIN _clone_cash_tx_map ctm ON ctm.old_id = e.cash_transaction_id",
    )
    .execute(&mut **tx)
    .await?;

    Ok(())
}

pub async fn archive_context(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<Result<ContextRecord, ContextMutationError>>, DbError> {
    let Some(existing) = find_owned_context(pool, user_id, context_id).await? else {
        return Ok(None);
    };

    if existing.main {
        return Ok(Some(Err(ContextMutationError::MainContextForbidden)));
    }

    let mut tx = pool.begin().await?;

    let updated = sqlx::query_as::<_, ContextRecord>(
        "UPDATE contexts \
         SET archived_at = COALESCE(archived_at, NOW()), updated_at = NOW() \
         WHERE id = $1 AND user_id = $2 \
         RETURNING id, user_id, source_context_id, name, description, main, cloned_at, archived_at, scenario_key",
    )
    .bind(context_id)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    // If active_context_id pointed at the newly archived context, reset it to main.
    let main_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM contexts WHERE user_id = $1 AND main = true LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(main_cid) = main_id
        && let Ok(main_i32) = i32::try_from(main_cid)
        && let Ok(archived_i32) = i32::try_from(context_id)
    {
        sqlx::query(
            "UPDATE user_preferences \
             SET active_context_id = $1, updated_at = NOW() \
             WHERE user_id = $2 AND active_context_id = $3",
        )
        .bind(main_i32)
        .bind(user_id)
        .bind(archived_i32)
        .execute(&mut *tx)
        .await?;
    }

    record_simple_audit_tx(
        &mut tx,
        SimpleAuditEntry {
            user_id,
            context_id: Some(context_id),
            action: "archive_context",
            item_type: "Context",
            item_id: context_id,
            event: AuditEventKind::Update,
            object: Some(json!({ "id": context_id, "archived": true })),
            object_changes: Some(json!({ "archived": [false, true] })),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Some(Ok(updated)))
}

pub async fn unarchive_context(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<Result<ContextRecord, ContextMutationError>>, DbError> {
    let Some(existing) = find_owned_context(pool, user_id, context_id).await? else {
        return Ok(None);
    };

    if existing.main {
        return Ok(Some(Err(ContextMutationError::MainContextForbidden)));
    }

    let updated = sqlx::query_as::<_, ContextRecord>(
        "UPDATE contexts \
         SET archived_at = NULL, updated_at = NOW() \
         WHERE id = $1 AND user_id = $2 \
         RETURNING id, user_id, source_context_id, name, description, main, cloned_at, archived_at, scenario_key",
    )
    .bind(context_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let mut audit_tx = pool.begin().await?;
    record_simple_audit_tx(
        &mut audit_tx,
        SimpleAuditEntry {
            user_id,
            context_id: Some(context_id),
            action: "unarchive_context",
            item_type: "Context",
            item_id: context_id,
            event: AuditEventKind::Update,
            object: Some(json!({ "id": context_id, "archived": false })),
            object_changes: Some(json!({ "archived": [true, false] })),
        },
    )
    .await?;
    audit_tx.commit().await?;

    Ok(Some(Ok(updated)))
}

pub async fn switch_active_context(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<Result<ContextRecord, ContextMutationError>>, DbError> {
    let Some(existing) = find_owned_context(pool, user_id, context_id).await? else {
        return Ok(None);
    };

    if existing.archived_at.is_some() {
        return Ok(Some(Err(ContextMutationError::ContextArchived)));
    }

    if let Ok(cid_i32) = i32::try_from(context_id) {
        sqlx::query(
            "UPDATE user_preferences \
             SET active_context_id = $1, updated_at = NOW() \
             WHERE user_id = $2",
        )
        .bind(cid_i32)
        .bind(user_id)
        .execute(pool)
        .await?;
    }

    Ok(Some(Ok(existing)))
}

pub async fn delete_derived_context(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<Result<(), ContextMutationError>>, DbError> {
    let Some(existing) = find_owned_context(pool, user_id, context_id).await? else {
        return Ok(None);
    };

    if existing.main {
        return Ok(Some(Err(ContextMutationError::MainContextForbidden)));
    }
    if existing.archived_at.is_none() {
        return Ok(Some(Err(ContextMutationError::ArchiveRequired)));
    }

    let child_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM contexts WHERE source_context_id = $1",
    )
    .bind(context_id)
    .fetch_one(pool)
    .await?;

    if child_count > 0 {
        return Ok(Some(Err(ContextMutationError::HasDerivedContexts)));
    }

    let mut tx = pool.begin().await?;
    if let Err(err) = purge_context_dependents_tx(&mut tx, context_id).await {
        if matches!(err, DbError::Sqlx(sqlx::Error::Database(ref db_err)) if db_err.is_foreign_key_violation())
        {
            return Ok(Some(Err(ContextMutationError::HasDependentRecords)));
        }
        return Err(err);
    }

    match purge_context_parents_tx(&mut tx, user_id, context_id).await {
        Ok(()) => {
            record_simple_audit_tx(
                &mut tx,
                SimpleAuditEntry {
                    user_id,
                    context_id: None,
                    action: "delete_context",
                    item_type: "Context",
                    item_id: context_id,
                    event: AuditEventKind::Destroy,
                    object: Some(json!({ "id": context_id })),
                    object_changes: None,
                },
            )
            .await?;
            tx.commit().await?;
            Ok(Some(Ok(())))
        }
        Err(DbError::Sqlx(sqlx::Error::Database(ref db_err)))
            if db_err.is_foreign_key_violation() =>
        {
            Ok(Some(Err(ContextMutationError::HasDependentRecords)))
        }
        Err(err) => Err(err),
    }
}

async fn purge_context_dependents_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context_id: i64,
) -> Result<(), DbError> {
    sqlx::query(
        "DELETE FROM exchanges WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE context_id = $1) \
         OR entity_transaction_id IN ( \
           SELECT et.id FROM entity_transactions et WHERE \
             (et.transactable_type = 'Subscription' AND et.transactable_id IN (SELECT id FROM finance_subscriptions WHERE context_id = $1)) \
             OR (et.transactable_type = 'CashTransaction' AND et.transactable_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)) \
             OR (et.transactable_type = 'CardTransaction' AND et.transactable_id IN (SELECT id FROM card_transactions WHERE context_id = $1)) \
             OR (et.transactable_type = 'LineItem' AND et.transactable_id IN ( \
               SELECT id FROM line_items WHERE \
                 (transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)) \
                 OR (transactable_type = 'CardTransaction' AND transactable_id IN (SELECT id FROM card_transactions WHERE context_id = $1)) \
             )) \
         )",
    )
    .bind(context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM installments WHERE \
         (installment_type = 'CashInstallment' AND cash_transaction_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)) \
         OR (installment_type = 'CardInstallment' AND card_transaction_id IN (SELECT id FROM card_transactions WHERE context_id = $1))",
    )
    .bind(context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query("DELETE FROM investments WHERE context_id = $1")
        .bind(context_id)
        .execute(&mut **tx)
        .await?;

    sqlx::query(
        "DELETE FROM piggy_banks WHERE \
         source_cash_transaction_id IN (SELECT id FROM cash_transactions WHERE context_id = $1) \
         OR return_cash_transaction_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)",
    )
    .bind(context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM budget_categories WHERE budget_id IN (SELECT id FROM budgets WHERE context_id = $1)",
    )
    .bind(context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM budget_entities WHERE budget_id IN (SELECT id FROM budgets WHERE context_id = $1)",
    )
    .bind(context_id)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

async fn purge_context_parents_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
) -> Result<(), DbError> {
    sqlx::query(
        "DELETE FROM category_transactions WHERE \
         (transactable_type = 'Subscription' AND transactable_id IN (SELECT id FROM finance_subscriptions WHERE context_id = $1)) \
         OR (transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)) \
         OR (transactable_type = 'CardTransaction' AND transactable_id IN (SELECT id FROM card_transactions WHERE context_id = $1)) \
         OR (transactable_type = 'Investment' AND transactable_id IN (SELECT id FROM investments WHERE context_id = $1)) \
         OR (transactable_type = 'LineItem' AND transactable_id IN ( \
           SELECT id FROM line_items WHERE \
             (transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)) \
             OR (transactable_type = 'CardTransaction' AND transactable_id IN (SELECT id FROM card_transactions WHERE context_id = $1)) \
         ))",
    )
    .bind(context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM entity_transactions WHERE \
         (transactable_type = 'Subscription' AND transactable_id IN (SELECT id FROM finance_subscriptions WHERE context_id = $1)) \
         OR (transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)) \
         OR (transactable_type = 'CardTransaction' AND transactable_id IN (SELECT id FROM card_transactions WHERE context_id = $1)) \
         OR (transactable_type = 'LineItem' AND transactable_id IN ( \
           SELECT id FROM line_items WHERE \
             (transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)) \
             OR (transactable_type = 'CardTransaction' AND transactable_id IN (SELECT id FROM card_transactions WHERE context_id = $1)) \
         ))",
    )
    .bind(context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM active_storage_attachments WHERE name = 'receipts' AND ( \
         (record_type = 'CashTransaction' AND record_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)) \
         OR (record_type = 'CardTransaction' AND record_id IN (SELECT id FROM card_transactions WHERE context_id = $1)) \
         OR (record_type = 'LineItem' AND record_id IN ( \
           SELECT id FROM line_items WHERE \
             (transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)) \
             OR (transactable_type = 'CardTransaction' AND transactable_id IN (SELECT id FROM card_transactions WHERE context_id = $1)) \
         )) \
        )",
    )
    .bind(context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM line_items WHERE \
         (transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)) \
         OR (transactable_type = 'CardTransaction' AND transactable_id IN (SELECT id FROM card_transactions WHERE context_id = $1))",
    )
    .bind(context_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query("DELETE FROM fiscal_document_links WHERE context_id = $1")
        .bind(context_id)
        .execute(&mut **tx)
        .await?;

    sqlx::query("DELETE FROM \"references\" WHERE context_id = $1")
        .bind(context_id)
        .execute(&mut **tx)
        .await?;

    sqlx::query("DELETE FROM card_transactions WHERE context_id = $1")
        .bind(context_id)
        .execute(&mut **tx)
        .await?;

    sqlx::query("DELETE FROM cash_transactions WHERE context_id = $1")
        .bind(context_id)
        .execute(&mut **tx)
        .await?;

    sqlx::query("DELETE FROM budgets WHERE context_id = $1")
        .bind(context_id)
        .execute(&mut **tx)
        .await?;

    sqlx::query("DELETE FROM finance_subscriptions WHERE context_id = $1")
        .bind(context_id)
        .execute(&mut **tx)
        .await?;

    sqlx::query("DELETE FROM contexts WHERE id = $1 AND user_id = $2")
        .bind(context_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_trims_context_names() {
        assert_eq!(validate_context_name("  "), None);
        assert_eq!(validate_context_name(""), None);
        assert_eq!(validate_context_name(&"a".repeat(256)), None);
        assert_eq!(
            validate_context_name("  2027 Budget Plan "),
            Some("2027 Budget Plan".to_owned())
        );
    }
}
