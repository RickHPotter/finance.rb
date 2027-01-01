use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
use finance_domain::{
    APP_TIMEZONE, AuditEventKind, AuditSource, Cents, InstallmentSnapshot, add_months_clamped,
    brasilia_naive_to_utc_naive, can_destroy_with_history, can_edit_unpaid_future_installments,
    has_paid_history, split_installments, to_brasilia, utc_from_naive,
};
use serde_json::json;
use sqlx::{FromRow, PgPool};

use crate::pool::DbError;
use crate::repos::actionable_messages::{
    PaidStateSyncNotificationParams, SharedStructureUpdateParams,
    emit_paid_state_sync_notification_tx, emit_shared_structure_update_notification_tx,
};
use crate::repos::audits::{
    BeginAuditOperationInput, SimpleAuditEntry, begin_audit_operation_tx,
    record_graph_diff_audit_tx, record_simple_audit_tx, snapshot_cash_tx_graph_tx,
};
use crate::repos::card_transactions::{
    MonthYearCount, TxCategoryChip, TxEntityChip, TxLineItemChip, fetch_allocations_for_tx_ids,
    fetch_line_items_and_attachments_for_tx_ids,
};
use crate::types::cents_to_pg;

#[derive(Debug, Clone, FromRow)]
pub struct CashTransactionRecord {
    pub id: i64,
    pub user_id: i64,
    pub context_id: i64,
    pub description: String,
    pub comment: Option<String>,
    pub date: NaiveDateTime,
    pub month: i32,
    pub year: i32,
    pub starting_price: i32,
    pub price: i32,
    pub paid: Option<bool>,
    pub imported: Option<bool>,
    pub cash_transaction_type: Option<String>,
    pub cash_installments_count: i32,
    pub user_card_id: Option<i64>,
    pub user_bank_account_id: Option<i64>,
    pub friend_notification_intent: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct CashInstallmentRecord {
    pub id: i64,
    pub cash_transaction_id: Option<i64>,
    pub number: i32,
    pub date: NaiveDateTime,
    pub month: i32,
    pub year: i32,
    pub starting_price: i32,
    pub price: i32,
    pub balance: Option<i32>,
    pub paid: Option<bool>,
    pub order_id: Option<i32>,
}

#[derive(Debug, Clone, Default)]
pub struct CashTransactionFilter {
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub paid: Option<bool>,
    pub search: Option<String>,
    pub user_bank_account_id: Option<i64>,
    pub category_id: Option<i64>,
    pub entity_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct CashInstallmentOverrideInput {
    pub id: Option<i64>,
    pub number: i32,
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    pub month: i32,
    pub year: i32,
    pub price: Cents,
    pub paid: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct CreateCashTransactionInput {
    pub description: String,
    pub comment: Option<String>,
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    pub price: Cents,
    pub installments_count: u32,
    pub paid: Option<bool>,
    pub user_bank_account_id: Option<i64>,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
    pub reference_month_year: Option<(i32, i32)>,
    pub custom_installments: Option<Vec<CashInstallmentOverrideInput>>,
    pub friend_notification_intent: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateCashTransactionInput {
    pub description: Option<String>,
    pub comment: Option<Option<String>>,
    pub date: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
    pub price: Option<Cents>,
    pub user_bank_account_id: Option<Option<i64>>,
    pub category_ids: Option<Vec<i64>>,
    pub entity_ids: Option<Vec<i64>>,
    pub historical_correction_confirmation: bool,
    pub custom_installments: Option<Vec<CashInstallmentOverrideInput>>,
    pub friend_notification_intent: Option<Option<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct CashInstallmentIndexFilter {
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub month_years: Vec<i32>,
    pub all_month_years: bool,
    pub paid_state: Option<String>,
    pub search: Option<String>,
    pub user_bank_account_id: Option<i64>,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
    pub from_ct_price: Option<Cents>,
    pub to_ct_price: Option<Cents>,
    pub from_price: Option<Cents>,
    pub to_price: Option<Cents>,
    pub from_installments_count: Option<i32>,
    pub to_installments_count: Option<i32>,
    pub from_date: Option<NaiveDate>,
    pub to_date: Option<NaiveDate>,
    pub exchange_bound_type: Option<String>,
    pub sort: Option<String>,
    pub direction: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct CashInstallmentIndexRow {
    pub installment_id: i64,
    pub cash_transaction_id: i64,
    pub user_bank_account_id: Option<i64>,
    pub user_bank_account_name: Option<String>,
    pub user_card_id: Option<i64>,
    pub cash_transaction_type: Option<String>,
    pub description: String,
    pub comment: Option<String>,
    pub installment_date: NaiveDateTime,
    pub transaction_date: NaiveDateTime,
    pub month: i32,
    pub year: i32,
    pub number: i32,
    pub cash_installments_count: i32,
    pub price: i32,
    pub transaction_price: i32,
    pub balance: i32,
    pub paid: bool,
    pub transaction_paid: bool,
    pub order_id: Option<i32>,
    pub investment_type_id: Option<i64>,
    pub can_be_destroyed: bool,
}

#[derive(Debug, Clone)]
pub struct CashInstallmentIndexResult {
    pub rows: Vec<CashInstallmentIndexRow>,
    pub categories_by_tx: HashMap<i64, Vec<TxCategoryChip>>,
    pub entities_by_tx: HashMap<i64, Vec<TxEntityChip>>,
    pub line_items_by_tx: HashMap<i64, Vec<TxLineItemChip>>,
    pub attachments_count_by_tx: HashMap<i64, usize>,
    pub month_year_counts: Vec<MonthYearCount>,
    pub available_years: Vec<i32>,
    pub default_month_year: Option<i32>,
    pub active_month_years: Vec<i32>,
    pub default_sort_order: String,
    pub total_filtered_cents: Cents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CashTxError {
    InvalidDescription,
    InvalidInstallmentCount,
    InvalidPrice,
    BankAccountNotOwned,
    CategoryNotOwned,
    EntityNotOwned,
    PaidHistoryLocked,
    PaidHistoryDateInvalid,
    PaidHistoryDestroyForbidden,
    InvalidBulkSelection,
    InvalidBulkDate,
    InvalidBulkPartialPayment,
}

pub(crate) async fn sync_user_bank_account_counters_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    bank_account_id: i64,
) -> Result<(), DbError> {
    let (count, total): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(price), 0) FROM cash_transactions WHERE user_bank_account_id = $1",
    )
    .bind(bank_account_id)
    .fetch_one(&mut **tx)
    .await?;
    let count_i32 = i32::try_from(count).unwrap_or(i32::MAX);
    let total_i32 = i32::try_from(total).unwrap_or(i32::MAX);
    sqlx::query(
        "UPDATE user_bank_accounts SET cash_transactions_count = $1, cash_transactions_total = $2, updated_at = NOW() WHERE id = $3",
    )
    .bind(count_i32)
    .bind(total_i32)
    .bind(bank_account_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) async fn collect_tx_allocation_ids_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    transactable_type: &str,
    transactable_id: i64,
) -> Result<(Vec<i64>, Vec<i64>), DbError> {
    let cat_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT ct.category_id \
         FROM category_transactions ct \
         LEFT JOIN line_items li ON ct.transactable_type = 'LineItem' AND li.id = ct.transactable_id \
         WHERE (ct.transactable_type = $1 AND ct.transactable_id = $2) \
            OR (li.transactable_type = $1 AND li.transactable_id = $2)",
    )
    .bind(transactable_type)
    .bind(transactable_id)
    .fetch_all(&mut **tx)
    .await?;
    let ent_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT et.entity_id \
         FROM entity_transactions et \
         LEFT JOIN line_items li ON et.transactable_type = 'LineItem' AND li.id = et.transactable_id \
         WHERE (et.transactable_type = $1 AND et.transactable_id = $2) \
            OR (li.transactable_type = $1 AND li.transactable_id = $2)",
    )
    .bind(transactable_type)
    .bind(transactable_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok((cat_ids, ent_ids))
}

pub(crate) async fn sync_category_and_entity_rollups_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    category_ids: &[i64],
    entity_ids: &[i64],
) -> Result<(), DbError> {
    let dedup_cats: Vec<i64> = category_ids
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !dedup_cats.is_empty() {
        crate::repos::line_items::refresh_category_rollup_stats_tx(tx, &dedup_cats).await?;
    }
    let dedup_ents: Vec<i64> = entity_ids
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    for eid in dedup_ents {
        crate::repos::entities::refresh_entity_aggregates_tx(tx.as_mut(), user_id, eid).await?;
    }
    Ok(())
}

pub(crate) async fn sync_cash_tx_rollups_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    cash_tx_id: i64,
    extra_cats: &[i64],
    extra_ents: &[i64],
    extra_banks: &[i64],
) -> Result<(), DbError> {
    let (mut cats, mut ents) =
        collect_tx_allocation_ids_tx(tx, "CashTransaction", cash_tx_id).await?;
    cats.extend_from_slice(extra_cats);
    ents.extend_from_slice(extra_ents);
    sync_category_and_entity_rollups_tx(tx, user_id, &cats, &ents).await?;

    let mut banks: BTreeSet<i64> = extra_banks.iter().copied().collect();
    if let Some(current_bank) = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT user_bank_account_id FROM cash_transactions WHERE id = $1 LIMIT 1",
    )
    .bind(cash_tx_id)
    .fetch_optional(&mut **tx)
    .await?
    .flatten()
    {
        banks.insert(current_bank);
    }
    for bid in banks {
        sync_user_bank_account_counters_tx(tx, bid).await?;
    }
    Ok(())
}

pub(crate) async fn sync_card_tx_rollups_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    card_tx_id: i64,
    extra_cats: &[i64],
    extra_ents: &[i64],
) -> Result<(), DbError> {
    let (mut cats, mut ents) =
        collect_tx_allocation_ids_tx(tx, "CardTransaction", card_tx_id).await?;
    cats.extend_from_slice(extra_cats);
    ents.extend_from_slice(extra_ents);
    sync_category_and_entity_rollups_tx(tx, user_id, &cats, &ents).await
}

#[must_use]
pub fn validate_description(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 255 {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

#[must_use]
pub fn default_paid_for_date(date: NaiveDate, explicit: Option<bool>, today: NaiveDate) -> bool {
    explicit.unwrap_or(today >= date)
}

#[must_use]
pub fn default_paid_for_timestamp(
    ts_utc: NaiveDateTime,
    explicit: Option<bool>,
    now_utc: NaiveDateTime,
) -> bool {
    explicit.unwrap_or(now_utc >= ts_utc)
}

fn default_local_cash_time() -> NaiveTime {
    NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default()
}

#[must_use]
pub fn compute_propagated_unpaid_dates(
    installments: &[CashInstallmentRecord],
    new_parent_date: NaiveDate,
) -> Vec<(i64, NaiveDate)> {
    let anchor_day = new_parent_date.day();
    installments
        .iter()
        .filter(|inst| !inst.paid.unwrap_or(false))
        .filter_map(|inst| {
            let offset = u32::try_from(inst.number.saturating_sub(1)).ok()?;
            let next_date = add_months_clamped(new_parent_date, offset, anchor_day)?;
            Some((inst.id, next_date))
        })
        .collect()
}

pub async fn list_cash_transactions(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    filter: &CashTransactionFilter,
) -> Result<Vec<CashTransactionRecord>, DbError> {
    let search_pattern = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    let rows = sqlx::query_as::<_, CashTransactionRecord>(
        "SELECT id, user_id, context_id, description, comment, date, month, year, \
                starting_price, price, paid, imported, cash_transaction_type, \
                cash_installments_count, user_card_id, user_bank_account_id, \
                friend_notification_intent \
         FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 \
           AND ($3::integer IS NULL OR year = $3) \
           AND ($4::integer IS NULL OR month = $4) \
           AND ($5::boolean IS NULL OR paid = $5) \
           AND ($6::text IS NULL OR unaccent(description) ILIKE unaccent($6)) \
           AND ($7::bigint IS NULL OR user_bank_account_id = $7) \
           AND ($8::bigint IS NULL OR EXISTS ( \
             SELECT 1 FROM category_transactions ct \
             LEFT JOIN categories c ON c.id = ct.category_id \
             WHERE ct.transactable_type = 'CashTransaction' \
               AND ct.transactable_id = cash_transactions.id \
               AND (ct.category_id = $8 OR c.parent_category_id = $8) \
           )) \
           AND ($9::bigint IS NULL OR EXISTS ( \
             SELECT 1 FROM entity_transactions et \
             WHERE et.transactable_type = 'CashTransaction' \
               AND et.transactable_id = cash_transactions.id \
               AND et.entity_id = $9 \
           )) \
         ORDER BY date DESC, id DESC",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(filter.year)
    .bind(filter.month)
    .bind(filter.paid)
    .bind(search_pattern)
    .bind(filter.user_bank_account_id)
    .bind(filter.category_id)
    .bind(filter.entity_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn find_cash_transaction_with_installments(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    id: i64,
) -> Result<Option<(CashTransactionRecord, Vec<CashInstallmentRecord>)>, DbError> {
    let tx_row = sqlx::query_as::<_, CashTransactionRecord>(
        "SELECT id, user_id, context_id, description, comment, date, month, year, \
                starting_price, price, paid, imported, cash_transaction_type, \
                cash_installments_count, user_card_id, user_bank_account_id, \
                friend_notification_intent \
         FROM cash_transactions \
         WHERE id = $1 AND user_id = $2 AND context_id = $3 \
         LIMIT 1",
    )
    .bind(id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(pool)
    .await?;

    let Some(parent) = tx_row else {
        return Ok(None);
    };

    let installments = fetch_installments_for_cash_tx(pool, parent.id).await?;
    Ok(Some((parent, installments)))
}

pub async fn fetch_installments_for_cash_tx(
    pool: &PgPool,
    cash_transaction_id: i64,
) -> Result<Vec<CashInstallmentRecord>, DbError> {
    let rows = sqlx::query_as::<_, CashInstallmentRecord>(
        "SELECT id, cash_transaction_id, number, date, month, year, \
                starting_price, price, balance, paid, order_id \
         FROM installments \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 \
         ORDER BY number ASC, id ASC",
    )
    .bind(cash_transaction_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

#[allow(clippy::too_many_lines)]
pub async fn create_cash_transaction(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: CreateCashTransactionInput,
) -> Result<Result<(CashTransactionRecord, Vec<CashInstallmentRecord>), CashTxError>, DbError> {
    let Some(description) = validate_description(&input.description) else {
        return Ok(Err(CashTxError::InvalidDescription));
    };

    let Ok(price_i32) = cents_to_pg(input.price) else {
        return Ok(Err(CashTxError::InvalidPrice));
    };

    let Ok(plan) = split_installments(input.price, input.installments_count, input.date) else {
        return Ok(Err(CashTxError::InvalidInstallmentCount));
    };

    if let Err(err) = validate_create_ownership(pool, user_id, &input).await? {
        return Ok(Err(err));
    }

    let local_time = input.time.unwrap_or_else(default_local_cash_time);
    let now_utc = chrono::Utc::now().naive_utc();
    let (all_paid, count_i32, parent_price_i32, tx_ts, parent_year, parent_month) =
        if let Some(custom_items) = input.custom_installments.as_deref()
            && !custom_items.is_empty()
        {
            let mut sum = 0_i64;
            let mut paid_all = true;
            for item in custom_items {
                sum += item.price.as_i64();
                if !item.paid.unwrap_or_else(|| input.paid.unwrap_or(false)) {
                    paid_all = false;
                }
            }
            let Ok(sum_i32) = i32::try_from(sum) else {
                return Ok(Err(CashTxError::InvalidPrice));
            };
            let first = &custom_items[0];
            let first_time = first.time.unwrap_or(local_time);
            let first_ts = brasilia_naive_to_utc_naive(first.date.and_time(first_time));
            (
                paid_all,
                i32::try_from(custom_items.len()).unwrap_or(1),
                sum_i32,
                first_ts,
                first.year,
                first.month,
            )
        } else {
            let default_paid = input.paid.unwrap_or(false);
            let (py, pm) = input.reference_month_year.unwrap_or_else(|| {
                (
                    input.date.year(),
                    i32::try_from(input.date.month()).unwrap_or(1),
                )
            });
            (
                default_paid,
                i32::try_from(input.installments_count).unwrap_or(1),
                price_i32,
                brasilia_naive_to_utc_naive(input.date.and_time(local_time)),
                py,
                pm,
            )
        };

    let mut tx = pool.begin().await?;

    let parent = sqlx::query_as::<_, CashTransactionRecord>(
        "INSERT INTO cash_transactions \
            (user_id, context_id, description, comment, date, month, year, starting_price, price, \
             paid, imported, cash_installments_count, user_bank_account_id, friend_notification_intent, created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9, false, $10, $11, $12, NOW(), NOW()) \
         RETURNING id, user_id, context_id, description, comment, date, month, year, \
                   starting_price, price, paid, imported, cash_transaction_type, \
                   cash_installments_count, user_card_id, user_bank_account_id, \
                   friend_notification_intent",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(description)
    .bind(input.comment)
    .bind(tx_ts)
    .bind(parent_month)
    .bind(parent_year)
    .bind(parent_price_i32)
    .bind(all_paid)
    .bind(count_i32)
    .bind(input.user_bank_account_id)
    .bind(input.friend_notification_intent)
    .fetch_one(&mut *tx)
    .await?;

    if let Some(custom_items) = input.custom_installments.as_deref()
        && !custom_items.is_empty()
    {
        insert_custom_cash_installments_tx(&mut tx, parent.id, custom_items, local_time, input.paid)
            .await?;
    } else {
        insert_cash_installments_tx(
            &mut tx,
            parent.id,
            &plan,
            local_time,
            input.paid,
            now_utc,
            count_i32,
            input.reference_month_year,
        )
        .await?;
    }

    for cat_id in input.category_ids {
        sqlx::query(
            "INSERT INTO category_transactions \
                (category_id, transactable_type, transactable_id, created_at, updated_at) \
             VALUES ($1, 'CashTransaction', $2, NOW(), NOW())",
        )
        .bind(cat_id)
        .bind(parent.id)
        .execute(&mut *tx)
        .await?;
    }

    for entity_id in input.entity_ids {
        sqlx::query(
            "INSERT INTO entity_transactions \
                (entity_id, transactable_type, transactable_id, is_payer, status, price, \
                 price_to_be_returned, exchanges_count, loan_return_percentage, created_at, updated_at) \
             VALUES ($1, 'CashTransaction', $2, false, 'pending', 0, 0, 0, 100.0, NOW(), NOW())",
        )
        .bind(entity_id)
        .bind(parent.id)
        .execute(&mut *tx)
        .await?;
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    sync_cash_tx_rollups_tx(&mut tx, user_id, parent.id, &[], &[], &[]).await?;
    let after_graph = snapshot_cash_tx_graph_tx(&mut tx, parent.id).await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "create_cash_transaction",
        &[],
        &after_graph,
    )
    .await?;
    tx.commit().await?;

    let installments = fetch_installments_for_cash_tx(pool, parent.id).await?;
    Ok(Ok((parent, installments)))
}

async fn validate_create_ownership(
    pool: &PgPool,
    user_id: i64,
    input: &CreateCashTransactionInput,
) -> Result<Result<(), CashTxError>, DbError> {
    if let Some(bank_id) = input.user_bank_account_id {
        let owned: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM user_bank_accounts WHERE id = $1 AND user_id = $2 LIMIT 1",
        )
        .bind(bank_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
        if owned.is_none() {
            return Ok(Err(CashTxError::BankAccountNotOwned));
        }
    }

    for &cat_id in &input.category_ids {
        let owned: Option<i64> =
            sqlx::query_scalar("SELECT id FROM categories WHERE id = $1 AND user_id = $2 LIMIT 1")
                .bind(cat_id)
                .bind(user_id)
                .fetch_optional(pool)
                .await?;
        if owned.is_none() {
            return Ok(Err(CashTxError::CategoryNotOwned));
        }
    }

    for &ent_id in &input.entity_ids {
        let owned: Option<i64> =
            sqlx::query_scalar("SELECT id FROM entities WHERE id = $1 AND user_id = $2 LIMIT 1")
                .bind(ent_id)
                .bind(user_id)
                .fetch_optional(pool)
                .await?;
        if owned.is_none() {
            return Ok(Err(CashTxError::EntityNotOwned));
        }
    }

    Ok(Ok(()))
}

async fn insert_custom_cash_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    parent_id: i64,
    items: &[CashInstallmentOverrideInput],
    fallback_time: NaiveTime,
    fallback_paid: Option<bool>,
) -> Result<(), DbError> {
    let count_i32 = i32::try_from(items.len()).unwrap_or(1);
    for (idx, item) in items.iter().enumerate() {
        let inst_time = item.time.unwrap_or(fallback_time);
        let inst_ts = brasilia_naive_to_utc_naive(item.date.and_time(inst_time));
        let inst_paid = item.paid.unwrap_or_else(|| fallback_paid.unwrap_or(false));
        let inst_price = cents_to_pg(item.price).map_err(|_| DbError::InvalidPoolSetting {
            detail: "installment price overflow",
        })?;
        let number = if item.number >= 1 {
            item.number
        } else {
            i32::try_from(idx + 1).unwrap_or(1)
        };
        sqlx::query(
            "INSERT INTO installments \
                (installment_type, cash_transaction_id, number, date, month, year, \
                 starting_price, price, paid, cash_installments_count, created_at, updated_at) \
             VALUES \
                ('CashInstallment', $1, $2, $3, $4, $5, $6, $6, $7, $8, NOW(), NOW())",
        )
        .bind(parent_id)
        .bind(number)
        .bind(inst_ts)
        .bind(item.month)
        .bind(item.year)
        .bind(inst_price)
        .bind(inst_paid)
        .bind(count_i32)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn insert_cash_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    parent_id: i64,
    plan: &[finance_domain::InstallmentPlanItem],
    local_time: NaiveTime,
    explicit_paid: Option<bool>,
    _now_utc: NaiveDateTime,
    count_i32: i32,
    reference_month_year: Option<(i32, i32)>,
) -> Result<(), DbError> {
    let inst_paid = explicit_paid.unwrap_or(false);
    for item in plan {
        let inst_ts = brasilia_naive_to_utc_naive(item.date.and_time(local_time));
        let inst_price = cents_to_pg(item.price).map_err(|_| DbError::InvalidPoolSetting {
            detail: "installment price overflow",
        })?;
        let (inst_year, inst_month) = if let Some((base_y, base_m)) = reference_month_year {
            let base = NaiveDate::from_ymd_opt(base_y, u32::try_from(base_m).unwrap_or(1), 1)
                .unwrap_or(item.date);
            let shifted = base
                .checked_add_months(chrono::Months::new(item.number.saturating_sub(1)))
                .unwrap_or(base);
            (
                shifted.year(),
                i32::try_from(shifted.month()).unwrap_or(1),
            )
        } else {
            (
                item.date.year(),
                i32::try_from(item.date.month()).unwrap_or(1),
            )
        };

        sqlx::query(
            "INSERT INTO installments \
                (installment_type, cash_transaction_id, number, date, month, year, \
                 starting_price, price, paid, cash_installments_count, created_at, updated_at) \
             VALUES \
                ('CashInstallment', $1, $2, $3, $4, $5, $6, $6, $7, $8, NOW(), NOW())",
        )
        .bind(parent_id)
        .bind(i32::try_from(item.number).unwrap_or(1))
        .bind(inst_ts)
        .bind(inst_month)
        .bind(inst_year)
        .bind(inst_price)
        .bind(inst_paid)
        .bind(count_i32)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}


#[allow(clippy::too_many_lines)]
pub async fn update_cash_transaction(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    id: i64,
    input: UpdateCashTransactionInput,
) -> Result<
    Option<Result<(CashTransactionRecord, Vec<CashInstallmentRecord>), CashTxError>>,
    DbError,
> {
    let Some((existing, installments)) =
        find_cash_transaction_with_installments(pool, user_id, context_id, id).await?
    else {
        return Ok(None);
    };

    let snapshots: Vec<InstallmentSnapshot> = installments
        .iter()
        .map(|i| InstallmentSnapshot {
            date: i.date.date(),
            paid: i.paid.unwrap_or(false),
        })
        .collect();

    let (next_description, propagated) = match validate_cash_update(
        pool,
        user_id,
        &existing,
        &installments,
        &snapshots,
        &input,
    )
    .await?
    {
        Ok(v) => v,
        Err(err) => return Ok(Some(Err(err))),
    };

    let next_comment = input.comment.unwrap_or_else(|| existing.comment.clone());
    let next_bank = input
        .user_bank_account_id
        .unwrap_or(existing.user_bank_account_id);
    let existing_brt = to_brasilia(utc_from_naive(existing.date));
    let next_date = input.date.unwrap_or_else(|| existing_brt.date_naive());
    let next_time = input.time.unwrap_or_else(|| existing_brt.time());
    let time_changed = input.time.is_some() && next_time != existing_brt.time();
    let next_date_ts = brasilia_naive_to_utc_naive(next_date.and_time(next_time));
    let next_month = i32::try_from(next_date.month()).unwrap_or(existing.month);
    let next_year = next_date.year();
    let now_utc = chrono::Utc::now().naive_utc();

    let mut tx = pool.begin().await?;
    let before_graph = snapshot_cash_tx_graph_tx(&mut tx, existing.id).await?;

    let (before_cats, before_ents) =
        collect_tx_allocation_ids_tx(&mut tx, "CashTransaction", existing.id).await?;
    let before_bank: Vec<i64> = existing.user_bank_account_id.into_iter().collect();

    let mut custom_parent_override: Option<(NaiveDateTime, i32, i32, i32, i32)> = None;
    if let Some(custom_items) = input.custom_installments.as_deref()
        && !custom_items.is_empty()
    {
        match apply_custom_cash_installments_tx(
            &mut tx,
            &existing,
            &installments,
            custom_items,
            next_time,
            input.historical_correction_confirmation,
        )
        .await?
        {
            Ok(summary) => custom_parent_override = Some(summary),
            Err(err) => return Ok(Some(Err(err))),
        }
    } else {
        if let Some(new_price) = input.price {
            let Ok(new_price_i32) = cents_to_pg(new_price) else {
                return Ok(Some(Err(CashTxError::InvalidPrice)));
            };
            if new_price_i32 != existing.price {
                resplit_cash_installments_tx(
                    &mut tx,
                    existing.id,
                    new_price,
                    new_price_i32,
                    next_date_ts.date(),
                    &installments,
                )
                .await?;
            }
        }

        apply_propagated_dates_tx(
            &mut tx,
            existing.id,
            &installments,
            propagated,
            next_time,
            time_changed,
            input.date.is_some() || time_changed,
            now_utc,
        )
        .await?;
    }

    let (final_ts, final_month, final_year, final_price, final_count) = match custom_parent_override
    {
        Some((ts, m, y, p, c)) => (ts, m, y, Some(p), Some(c)),
        None => (next_date_ts, next_month, next_year, None, None),
    };

    let next_intent = match input.friend_notification_intent {
        Some(v) => v,
        None => existing.friend_notification_intent.clone(),
    };

    if let (Some(fp), Some(fc)) = (final_price, final_count) {
        sqlx::query(
            "UPDATE cash_transactions \
             SET description = $1, comment = $2, date = $3, month = $4, year = $5, \
                 user_bank_account_id = $6, price = $7, starting_price = $7, \
                 cash_installments_count = $8, friend_notification_intent = $9, updated_at = NOW() \
             WHERE id = $10",
        )
        .bind(&next_description)
        .bind(next_comment)
        .bind(final_ts)
        .bind(final_month)
        .bind(final_year)
        .bind(next_bank)
        .bind(fp)
        .bind(fc)
        .bind(&next_intent)
        .bind(existing.id)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "UPDATE cash_transactions \
             SET description = $1, comment = $2, date = $3, month = $4, year = $5, \
                 user_bank_account_id = $6, friend_notification_intent = $7, updated_at = NOW() \
             WHERE id = $8",
        )
        .bind(&next_description)
        .bind(next_comment)
        .bind(final_ts)
        .bind(final_month)
        .bind(final_year)
        .bind(next_bank)
        .bind(&next_intent)
        .bind(existing.id)
        .execute(&mut *tx)
        .await?;
    }

    replace_cash_allocations_tx(
        &mut tx,
        existing.id,
        input.category_ids.as_deref(),
        input.entity_ids.as_deref(),
    )
    .await?;

    if custom_parent_override.is_some() {
        sync_cash_tx_paid_state_tx(
            &mut tx,
            existing.id,
            existing.cash_transaction_type.as_deref(),
        )
        .await?;
        let sync_op = begin_audit_operation_tx(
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
                    "action": "sync_shared_cash_installments",
                    "cash_transaction_id": existing.id,
                }),
            },
        )
        .await?
        .map_err(|_| DbError::InvalidPoolSetting {
            detail: "audit metadata overflow",
        })?;
        sync_shared_cash_installments_tx(
            &mut tx,
            user_id,
            context_id,
            existing.id,
            &[],
            sync_op.id,
            true,
        )
        .await?;
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    sync_cash_tx_rollups_tx(&mut tx, user_id, existing.id, &before_cats, &before_ents, &before_bank).await?;
    let after_graph = snapshot_cash_tx_graph_tx(&mut tx, existing.id).await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "update_cash_transaction",
        &before_graph,
        &after_graph,
    )
    .await?;
    tx.commit().await?;

    let refreshed = find_cash_transaction_with_installments(pool, user_id, context_id, id).await?;
    Ok(refreshed.map(Ok))
}

async fn validate_cash_update(
    pool: &PgPool,
    user_id: i64,
    existing: &CashTransactionRecord,
    installments: &[CashInstallmentRecord],
    snapshots: &[InstallmentSnapshot],
    input: &UpdateCashTransactionInput,
) -> Result<Result<(String, Vec<(i64, NaiveDate)>), CashTxError>, DbError> {
    let paid_history = has_paid_history(snapshots);

    let next_description = match &input.description {
        Some(raw) => match validate_description(raw) {
            Some(valid) => valid,
            None => return Ok(Err(CashTxError::InvalidDescription)),
        },
        None => existing.description.clone(),
    };

    let has_custom_installments = input
        .custom_installments
        .as_deref()
        .is_some_and(|items| !items.is_empty());

    if paid_history
        && !input.historical_correction_confirmation
        && !has_custom_installments
        && let Some(price) = input.price
    {
        let Ok(new_price_i32) = cents_to_pg(price) else {
            return Ok(Err(CashTxError::InvalidPrice));
        };
        if new_price_i32 != existing.price {
            return Ok(Err(CashTxError::PaidHistoryLocked));
        }
    }

    if let Some(Some(bank_id)) = input.user_bank_account_id {
        let owned: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM user_bank_accounts WHERE id = $1 AND user_id = $2 LIMIT 1",
        )
        .bind(bank_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
        if owned.is_none() {
            return Ok(Err(CashTxError::BankAccountNotOwned));
        }
    }

    let propagated = input
        .date
        .map_or_default(|new_date| compute_propagated_unpaid_dates(installments, new_date));

    if paid_history
        && !input.historical_correction_confirmation
        && !has_custom_installments
        && !propagated.is_empty()
    {
        let proposed_dates: Vec<NaiveDate> = propagated.iter().map(|(_, d)| *d).collect();
        if !can_edit_unpaid_future_installments(snapshots, &proposed_dates) {
            return Ok(Err(CashTxError::PaidHistoryDateInvalid));
        }
    }

    if let Some(ref cats) = input.category_ids {
        for &cat_id in cats {
            let owned: Option<i64> =
                sqlx::query_scalar("SELECT id FROM categories WHERE id = $1 AND user_id = $2 LIMIT 1")
                    .bind(cat_id)
                    .bind(user_id)
                    .fetch_optional(pool)
                    .await?;
            if owned.is_none() {
                return Ok(Err(CashTxError::CategoryNotOwned));
            }
        }
    }
    if let Some(ref ents) = input.entity_ids {
        for &ent_id in ents {
            let owned: Option<i64> =
                sqlx::query_scalar("SELECT id FROM entities WHERE id = $1 AND user_id = $2 LIMIT 1")
                    .bind(ent_id)
                    .bind(user_id)
                    .fetch_optional(pool)
                    .await?;
            if owned.is_none() {
                return Ok(Err(CashTxError::EntityNotOwned));
            }
        }
    }

    Ok(Ok((next_description, propagated)))
}

async fn replace_cash_allocations_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_transaction_id: i64,
    category_ids: Option<&[i64]>,
    entity_ids: Option<&[i64]>,
) -> Result<(), DbError> {
    if let Some(next_cats) = category_ids {
        sqlx::query(
            "DELETE FROM category_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
        )
        .bind(cash_transaction_id)
        .execute(&mut **tx)
        .await?;
        for &cid in next_cats {
            sqlx::query(
                "INSERT INTO category_transactions (category_id, transactable_type, transactable_id, created_at, updated_at) \
                 VALUES ($1, 'CashTransaction', $2, NOW(), NOW()) ON CONFLICT DO NOTHING",
            )
            .bind(cid)
            .bind(cash_transaction_id)
            .execute(&mut **tx)
            .await?;
        }
    }
    if let Some(next_ents) = entity_ids {
        sqlx::query(
            "DELETE FROM entity_transactions et \
             WHERE et.transactable_type = 'CashTransaction' AND et.transactable_id = $1 \
               AND NOT (et.entity_id = ANY($2)) \
               AND NOT EXISTS (SELECT 1 FROM exchanges ex WHERE ex.entity_transaction_id = et.id)",
        )
        .bind(cash_transaction_id)
        .bind(next_ents)
        .execute(&mut **tx)
        .await?;
        for &eid in next_ents {
            sqlx::query(
                "INSERT INTO entity_transactions (entity_id, transactable_type, transactable_id, is_payer, status, price, price_to_be_returned, exchanges_count, loan_return_percentage, created_at, updated_at) \
                 VALUES ($1, 'CashTransaction', $2, false, 'pending', 0, 0, 0, 100.0, NOW(), NOW()) ON CONFLICT DO NOTHING",
            )
            .bind(eid)
            .bind(cash_transaction_id)
            .execute(&mut **tx)
            .await?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
async fn apply_custom_cash_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    existing: &CashTransactionRecord,
    persisted: &[CashInstallmentRecord],
    items: &[CashInstallmentOverrideInput],
    fallback_time: NaiveTime,
    historical_correction_confirmation: bool,
) -> Result<Result<(NaiveDateTime, i32, i32, i32, i32), CashTxError>, DbError> {
    let mut sum_price = 0_i64;
    let mut first_tuple: Option<(NaiveDateTime, i32, i32)> = None;
    let mut kept_ids: HashSet<i64> = HashSet::new();
    let is_generated = matches!(
        existing.cash_transaction_type.as_deref(),
        Some("CardInstallment" | "CardAdvance" | "PiggyBank" | "piggy_bank_return")
    );
    let next_count = i32::try_from(items.len()).unwrap_or(1);

    for (idx, item) in items.iter().enumerate() {
        let desired_number = i32::try_from(idx + 1).unwrap_or(1);
        let matched = item
            .id
            .and_then(|id| persisted.iter().find(|p| p.id == id && !kept_ids.contains(&p.id)))
            .or_else(|| {
                persisted
                    .iter()
                    .find(|p| p.number == item.number && !kept_ids.contains(&p.id))
            });

        if let Some(target) = matched {
            kept_ids.insert(target.id);
            let target_brt = to_brasilia(utc_from_naive(target.date));
            let eff_time = item.time.unwrap_or_else(|| {
                if item.date == target_brt.date_naive() {
                    target_brt.time()
                } else {
                    fallback_time
                }
            });
            let eff_ts = brasilia_naive_to_utc_naive(item.date.and_time(eff_time));
            let eff_month = if (1..=12).contains(&item.month) {
                item.month
            } else {
                target.month
            };
            let eff_year = if item.year >= 1900 {
                item.year
            } else {
                target.year
            };
            let eff_price_i32 = if is_generated {
                target.price
            } else {
                match cents_to_pg(item.price) {
                    Ok(v) => v,
                    Err(_) => return Ok(Err(CashTxError::InvalidPrice)),
                }
            };

            let changed = eff_ts != target.date
                || eff_month != target.month
                || eff_year != target.year
                || eff_price_i32 != target.price;
            if changed && target.paid.unwrap_or(false) && !historical_correction_confirmation {
                return Ok(Err(CashTxError::PaidHistoryLocked));
            }

            if changed || target.number != desired_number {
                sqlx::query(
                    "UPDATE installments \
                     SET number = $1, date = $2, month = $3, year = $4, price = $5, \
                         starting_price = $5, cash_installments_count = $6, updated_at = NOW() \
                     WHERE id = $7",
                )
                .bind(desired_number)
                .bind(eff_ts)
                .bind(eff_month)
                .bind(eff_year)
                .bind(eff_price_i32)
                .bind(next_count)
                .bind(target.id)
                .execute(&mut **tx)
                .await?;
            }

            if desired_number == 1 {
                first_tuple = Some((eff_ts, eff_month, eff_year));
            }
            sum_price += i64::from(eff_price_i32);
        } else {
            if is_generated {
                continue;
            }
            let Ok(eff_price_i32) = cents_to_pg(item.price) else {
                return Ok(Err(CashTxError::InvalidPrice));
            };
            let eff_time = item.time.unwrap_or(fallback_time);
            let eff_ts = brasilia_naive_to_utc_naive(item.date.and_time(eff_time));
            let eff_month = if (1..=12).contains(&item.month) {
                item.month
            } else {
                i32::try_from(item.date.month()).unwrap_or(1)
            };
            let eff_year = if item.year >= 1900 {
                item.year
            } else {
                item.date.year()
            };
            let eff_paid = item.paid.unwrap_or(false);

            sqlx::query(
                "INSERT INTO installments \
                    (installment_type, cash_transaction_id, number, date, month, year, \
                     starting_price, price, paid, cash_installments_count, created_at, updated_at) \
                 VALUES ('CashInstallment', $1, $2, $3, $4, $5, $6, $6, $7, $8, NOW(), NOW())",
            )
            .bind(existing.id)
            .bind(desired_number)
            .bind(eff_ts)
            .bind(eff_month)
            .bind(eff_year)
            .bind(eff_price_i32)
            .bind(eff_paid)
            .bind(next_count)
            .execute(&mut **tx)
            .await?;

            if desired_number == 1 {
                first_tuple = Some((eff_ts, eff_month, eff_year));
            }
            sum_price += i64::from(eff_price_i32);
        }
    }

    if !is_generated {
        for p in persisted {
            if kept_ids.contains(&p.id) {
                continue;
            }
            if p.paid.unwrap_or(false) && !historical_correction_confirmation {
                return Ok(Err(CashTxError::PaidHistoryLocked));
            }
            sqlx::query("DELETE FROM installments WHERE id = $1")
                .bind(p.id)
                .execute(&mut **tx)
                .await?;
        }
    }

    let final_count = if is_generated {
        i32::try_from(persisted.len()).unwrap_or(1)
    } else {
        sqlx::query(
            "UPDATE installments SET cash_installments_count = $1, updated_at = NOW() \
             WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $2",
        )
        .bind(next_count)
        .bind(existing.id)
        .execute(&mut **tx)
        .await?;
        next_count
    };

    let final_price_i32 = i32::try_from(sum_price).map_err(|_| DbError::InvalidPoolSetting {
        detail: "cash transaction total overflow",
    })?;
    let (parent_ts, parent_month, parent_year) =
        first_tuple.unwrap_or((existing.date, existing.month, existing.year));
    Ok(Ok((
        parent_ts,
        parent_month,
        parent_year,
        final_price_i32,
        final_count,
    )))
}

async fn resplit_cash_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    parent_id: i64,
    new_price: Cents,
    new_price_i32: i32,
    anchor_date: NaiveDate,
    installments: &[CashInstallmentRecord],
) -> Result<(), DbError> {
    let count = u32::try_from(installments.len().max(1)).unwrap_or(1);
    let resplit = split_installments(new_price, count, anchor_date).map_err(|_| {
        DbError::InvalidPoolSetting {
            detail: "invalid installment split",
        }
    })?;

    sqlx::query(
        "UPDATE cash_transactions SET price = $1, starting_price = $1, updated_at = NOW() WHERE id = $2",
    )
    .bind(new_price_i32)
    .bind(parent_id)
    .execute(&mut **tx)
    .await?;

    for (inst, plan_item) in installments.iter().zip(resplit.iter()) {
        let p_i32 = cents_to_pg(plan_item.price).map_err(|_| DbError::InvalidPoolSetting {
            detail: "installment price overflow",
        })?;
        sqlx::query(
            "UPDATE installments SET price = $1, starting_price = $1, updated_at = NOW() WHERE id = $2",
        )
        .bind(p_i32)
        .bind(inst.id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}


#[allow(clippy::too_many_arguments)]
async fn apply_propagated_dates_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    parent_id: i64,
    installments: &[CashInstallmentRecord],
    propagated: Vec<(i64, NaiveDate)>,
    next_time: NaiveTime,
    time_changed: bool,
    datetime_edited: bool,
    now_utc: NaiveDateTime,
) -> Result<(), DbError> {
    let date_map: HashMap<i64, NaiveDate> = propagated.into_iter().collect();
    let mut paid_synced = false;

    for inst in installments {
        let is_paid = inst.paid.unwrap_or(false);
        if is_paid {
            continue;
        }
        let maybe_new_date = date_map.get(&inst.id).copied();
        if maybe_new_date.is_none() && !time_changed {
            continue;
        }
        let eff_date =
            maybe_new_date.unwrap_or_else(|| to_brasilia(utc_from_naive(inst.date)).date_naive());
        let inst_ts = brasilia_naive_to_utc_naive(eff_date.and_time(next_time));
        let auto_paid = datetime_edited && inst.date > now_utc && inst_ts <= now_utc;
        if auto_paid {
            paid_synced = true;
        }
        if let Some(new_date) = maybe_new_date {
            sqlx::query(
                "UPDATE installments SET date = $1, month = $2, year = $3, paid = CASE WHEN $4 THEN true ELSE paid END, updated_at = NOW() WHERE id = $5",
            )
            .bind(inst_ts)
            .bind(i32::try_from(new_date.month()).unwrap_or(1))
            .bind(new_date.year())
            .bind(auto_paid)
            .bind(inst.id)
            .execute(&mut **tx)
            .await?;
        } else {
            sqlx::query(
                "UPDATE installments SET date = $1, paid = CASE WHEN $2 THEN true ELSE paid END, updated_at = NOW() WHERE id = $3",
            )
            .bind(inst_ts)
            .bind(auto_paid)
            .bind(inst.id)
            .execute(&mut **tx)
            .await?;
        }
    }

    if paid_synced {
        sync_cash_tx_paid_state_tx(tx, parent_id, None).await?;
    }
    Ok(())
}


pub async fn toggle_cash_installment_paid(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    cash_transaction_id: i64,
    installment_id: i64,
) -> Result<Option<(CashTransactionRecord, Vec<CashInstallmentRecord>)>, DbError> {
    let Some((parent, installments)) =
        find_cash_transaction_with_installments(pool, user_id, context_id, cash_transaction_id)
            .await?
    else {
        return Ok(None);
    };

    let Some(target) = installments.iter().find(|i| i.id == installment_id) else {
        return Ok(None);
    };

    let next_paid = !target.paid.unwrap_or(false);

    let mut tx = pool.begin().await?;

    sqlx::query("UPDATE installments SET paid = $1, updated_at = NOW() WHERE id = $2")
        .bind(next_paid)
        .bind(installment_id)
        .execute(&mut *tx)
        .await?;

    let unpaid_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM installments \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 AND COALESCE(paid, false) = false",
    )
    .bind(parent.id)
    .fetch_one(&mut *tx)
    .await?;

    let all_paid = unpaid_count == 0;

    sqlx::query("UPDATE cash_transactions SET paid = $1, updated_at = NOW() WHERE id = $2")
        .bind(all_paid)
        .bind(parent.id)
        .execute(&mut *tx)
        .await?;

    if parent.cash_transaction_type.as_deref() == Some("CardInstallment") {
        sqlx::query(
            "UPDATE installments SET paid = $1, updated_at = NOW() \
             WHERE installment_type = 'CardInstallment' AND cash_transaction_id = $2",
        )
        .bind(all_paid)
        .bind(parent.id)
        .execute(&mut *tx)
        .await?;
    }

    record_simple_audit_tx(
        &mut tx,
        SimpleAuditEntry {
            user_id,
            context_id: Some(context_id),
            action: "toggle_cash_installment_paid",
            item_type: "Installment",
            item_id: installment_id,
            event: AuditEventKind::Update,
            object: Some(json!({
                "id": installment_id,
                "cash_transaction_id": parent.id,
                "paid": next_paid,
            })),
            object_changes: Some(json!({
                "paid": [!next_paid, next_paid],
            })),
        },
    )
    .await?;

    if parent.cash_transaction_type.as_deref() == Some("Exchange") {
        sync_exchange_projection_back_to_source_tx(&mut tx, parent.id).await?;
    }

    let op = begin_audit_operation_tx(
        &mut tx,
        BeginAuditOperationInput {
            actor_id: Some(user_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::Web,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({
                "action": "toggle_cash_installment_paid",
                "cash_transaction_id": parent.id,
                "installment_id": installment_id,
            }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    sync_shared_cash_installments_tx(
        &mut tx,
        user_id,
        context_id,
        parent.id,
        &[target.number],
        op.id,
        false,
    )
    .await?;

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;

    find_cash_transaction_with_installments(pool, user_id, context_id, cash_transaction_id).await
}

#[derive(Debug, FromRow)]
struct BulkCashInstallmentRow {
    id: i64,
    cash_transaction_id: i64,
    number: i32,
    date: NaiveDateTime,
    price: i32,
    cash_installments_count: Option<i32>,
    cash_transaction_type: Option<String>,
}

async fn sync_cash_tx_paid_state_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_transaction_id: i64,
    cash_transaction_type: Option<&str>,
) -> Result<(), DbError> {
    let unpaid_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM installments \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 AND COALESCE(paid, false) = false",
    )
    .bind(cash_transaction_id)
    .fetch_one(&mut **tx)
    .await?;

    let all_paid = unpaid_count == 0;
    sqlx::query("UPDATE cash_transactions SET paid = $1, updated_at = NOW() WHERE id = $2")
        .bind(all_paid)
        .bind(cash_transaction_id)
        .execute(&mut **tx)
        .await?;

    if cash_transaction_type == Some("CardInstallment") {
        sqlx::query(
            "UPDATE installments SET paid = $1, updated_at = NOW() \
             WHERE installment_type = 'CardInstallment' AND cash_transaction_id = $2",
        )
        .bind(all_paid)
        .bind(cash_transaction_id)
        .execute(&mut **tx)
        .await?;
    } else if cash_transaction_type == Some("Exchange") {
        sync_exchange_projection_back_to_source_tx(tx, cash_transaction_id).await?;
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn sync_exchange_projection_back_to_source_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    return_cash_tx_id: i64,
) -> Result<(), DbError> {
    let tx_row: Option<(Option<String>, Option<i64>, i64)> = sqlx::query_as(
        "SELECT cash_transaction_type, user_card_id, user_id FROM cash_transactions WHERE id = $1 LIMIT 1",
    )
    .bind(return_cash_tx_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((tx_type, user_card_id, owner_id)) = tx_row else {
        return Ok(());
    };
    if tx_type.as_deref() != Some("Exchange") {
        return Ok(());
    }

    let payer_ets: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT DISTINCT et.id, et.entity_id \
         FROM entity_transactions et \
         INNER JOIN exchanges ex ON ex.entity_transaction_id = et.id \
         WHERE ex.cash_transaction_id = $1 AND et.is_payer = true",
    )
    .bind(return_cash_tx_id)
    .fetch_all(&mut **tx)
    .await?;
    if payer_ets.len() != 1 {
        return Ok(());
    }
    let (payer_et_id, entity_id) = payer_ets[0];

    let desired_rows: Vec<(i32, NaiveDateTime, i32, i32, i32, bool)> = sqlx::query_as(
        "SELECT number, date, month, year, price, COALESCE(paid, false) \
         FROM installments \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 \
         ORDER BY number ASC, date ASC, id ASC",
    )
    .bind(return_cash_tx_id)
    .fetch_all(&mut **tx)
    .await?;
    if desired_rows.is_empty() {
        return Ok(());
    }

    let existing_exchanges: Vec<(i64, i32, String)> = sqlx::query_as(
        "SELECT id, number, bound_type FROM exchanges \
         WHERE entity_transaction_id = $1 AND exchange_type = 'monetary' \
         ORDER BY number ASC, date ASC, id ASC",
    )
    .bind(payer_et_id)
    .fetch_all(&mut **tx)
    .await?;
    let bound_type = existing_exchanges.first().map_or_else(
        || {
            if user_card_id.is_some() {
                "card_bound".to_owned()
            } else {
                "standalone".to_owned()
            }
        },
        |(_, _, bt)| bt.clone(),
    );
    let mut existing_by_number: HashMap<i32, i64> = existing_exchanges
        .into_iter()
        .map(|(id, num, _)| (num, id))
        .collect();

    let exchanges_count = i32::try_from(desired_rows.len()).unwrap_or(1);
    let total_price =
        i32::try_from(desired_rows.iter().map(|r| i64::from(r.4)).sum::<i64>()).unwrap_or(0);
    let all_paid = desired_rows.iter().all(|r| r.5);

    for (number, dt, month, year, price, _) in &desired_rows {
        if let Some(ex_id) = existing_by_number.remove(number) {
            sqlx::query(
                "UPDATE exchanges SET cash_transaction_id = $1, bound_type = $2, \
                 exchange_type = 'monetary', date = $3, month = $4, year = $5, \
                 price = $6, starting_price = $6, exchanges_count = $7, updated_at = NOW() \
                 WHERE id = $8",
            )
            .bind(return_cash_tx_id)
            .bind(&bound_type)
            .bind(dt)
            .bind(month)
            .bind(year)
            .bind(price)
            .bind(exchanges_count)
            .bind(ex_id)
            .execute(&mut **tx)
            .await?;
        } else {
            sqlx::query(
                "INSERT INTO exchanges \
                    (entity_transaction_id, cash_transaction_id, bound_type, exchange_type, \
                     number, date, month, year, price, starting_price, exchanges_count, \
                     created_at, updated_at) \
                 VALUES ($1, $2, $3, 'monetary', $4, $5, $6, $7, $8, $8, $9, NOW(), NOW())",
            )
            .bind(payer_et_id)
            .bind(return_cash_tx_id)
            .bind(&bound_type)
            .bind(number)
            .bind(dt)
            .bind(month)
            .bind(year)
            .bind(price)
            .bind(exchanges_count)
            .execute(&mut **tx)
            .await?;
        }
    }

    let stale_ids: Vec<i64> = existing_by_number.into_values().collect();
    if !stale_ids.is_empty() {
        sqlx::query("DELETE FROM exchanges WHERE id = ANY($1)")
            .bind(&stale_ids)
            .execute(&mut **tx)
            .await?;
    }

    let next_status = if all_paid { "finished" } else { "pending" };
    sqlx::query(
        "UPDATE entity_transactions SET price = $1, price_to_be_returned = $1, \
         exchanges_count = $2, status = $3, updated_at = NOW() WHERE id = $4",
    )
    .bind(total_price)
    .bind(exchanges_count)
    .bind(next_status)
    .bind(payer_et_id)
    .execute(&mut **tx)
    .await?;

    crate::repos::entities::refresh_entity_aggregates_tx(tx.as_mut(), owner_id, entity_id).await?;
    Ok(())
}

#[derive(Debug)]
struct SharedCounterpartInfo {
    counterpart_tx_id: i64,
    counterpart_user_id: i64,
    counterpart_context_id: i64,
    counterpart_count: i32,
    counterpart_price_sign: i32,
    counterpart_type: Option<String>,
    friendship_id: i64,
    friendship_policies: serde_json::Value,
    local_description: String,
    local_count: i32,
}

#[allow(clippy::too_many_lines)]
async fn resolve_shared_counterpart_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    local_tx_id: i64,
    local_user_id: i64,
) -> Result<Option<SharedCounterpartInfo>, DbError> {
    type LocalMeta = (
        i64,
        String,
        Option<String>,
        i32,
        Option<String>,
        Option<i64>,
    );
    let local_meta: Option<LocalMeta> = sqlx::query_as(
        "SELECT context_id, description, cash_transaction_type, cash_installments_count, \
                reference_transactable_type, reference_transactable_id \
         FROM cash_transactions WHERE id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind(local_tx_id)
    .bind(local_user_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((
        local_context_id,
        local_description,
        local_type,
        local_count,
        ref_type,
        ref_id,
    )) = local_meta
    else {
        return Ok(None);
    };

    let scenario_key: Option<String> =
        sqlx::query_scalar("SELECT scenario_key FROM contexts WHERE id = $1 LIMIT 1")
            .bind(local_context_id)
            .fetch_optional(&mut **tx)
            .await?
            .flatten();

    // Case A: sender's EXCHANGE RETURN -> friend's mirrored loan return (or reimbursement tx).
    if local_type.as_deref() == Some("Exchange") {
        let sender_source: Option<(i64, i64, i64, i64, serde_json::Value)> = sqlx::query_as(
            "SELECT DISTINCT et.transactable_id, f.id, f.user_id, f.friend_id, f.policies \
             FROM exchanges ex \
             INNER JOIN entity_transactions et ON et.id = ex.entity_transaction_id \
             INNER JOIN entities e ON e.id = et.entity_id \
             INNER JOIN friendships f ON f.id = e.friendship_id \
             WHERE ex.cash_transaction_id = $1 \
               AND et.transactable_type = 'CashTransaction' \
               AND et.is_payer = true \
               AND f.state = 'accepted' \
             LIMIT 1",
        )
        .bind(local_tx_id)
        .fetch_optional(&mut **tx)
        .await?;

        if let Some((source_tx_id, friendship_id, f_user_id, f_friend_id, policies)) = sender_source
        {
            let friend_id = if f_user_id == local_user_id {
                f_friend_id
            } else {
                f_user_id
            };
            let friend_ctx_id: Option<i64> = if let Some(sk) = scenario_key.as_deref() {
                sqlx::query_scalar(
                    "SELECT id FROM contexts WHERE user_id = $1 AND scenario_key::text = $2 LIMIT 1",
                )
                .bind(friend_id)
                .bind(sk)
                .fetch_optional(&mut **tx)
                .await?
            } else {
                sqlx::query_scalar(
                    "SELECT id FROM contexts WHERE user_id = $1 AND main = true LIMIT 1",
                )
                .bind(friend_id)
                .fetch_optional(&mut **tx)
                .await?
            };
            if let Some(f_ctx) = friend_ctx_id {
                let friend_root: Option<(i64, i32, i32, Option<String>)> = sqlx::query_as(
                    "SELECT id, cash_installments_count, price, cash_transaction_type \
                     FROM cash_transactions \
                     WHERE user_id = $1 AND context_id = $2 \
                       AND reference_transactable_type = 'CashTransaction' \
                       AND reference_transactable_id = $3 \
                     LIMIT 1",
                )
                .bind(friend_id)
                .bind(f_ctx)
                .bind(source_tx_id)
                .fetch_optional(&mut **tx)
                .await?;
                if let Some((root_id, root_count, root_price, root_type)) = friend_root {
                    let friend_child: Option<(i64, i32, i32, Option<String>)> = sqlx::query_as(
                        "SELECT id, cash_installments_count, price, cash_transaction_type \
                         FROM cash_transactions \
                         WHERE user_id = $1 AND context_id = $2 \
                           AND reference_transactable_type = 'CashTransaction' \
                           AND reference_transactable_id = $3 \
                           AND cash_transaction_type = 'Exchange' \
                         LIMIT 1",
                    )
                    .bind(friend_id)
                    .bind(f_ctx)
                    .bind(root_id)
                    .fetch_optional(&mut **tx)
                    .await?;
                    let (ct_id, ct_count, ct_price, ct_type) =
                        friend_child.unwrap_or((root_id, root_count, root_price, root_type));
                    return Ok(Some(SharedCounterpartInfo {
                        counterpart_tx_id: ct_id,
                        counterpart_user_id: friend_id,
                        counterpart_context_id: f_ctx,
                        counterpart_count: ct_count,
                        counterpart_price_sign: if ct_price < 0 { -1 } else { 1 },
                        counterpart_type: ct_type,
                        friendship_id,
                        friendship_policies: policies,
                        local_description,
                        local_count,
                    }));
                }
            }
        }
    }

    // Cases B & C: recipient's EXCHANGE RETURN (via local loan parent) or reimbursement EXCHANGE -> sender's EXCHANGE RETURN.
    if ref_type.as_deref() == Some("CashTransaction")
        && let Some(direct_ref_id) = ref_id
    {
        let direct_ref: Option<(i64, Option<String>, Option<i64>)> = sqlx::query_as(
            "SELECT user_id, reference_transactable_type, reference_transactable_id \
             FROM cash_transactions WHERE id = $1 LIMIT 1",
        )
        .bind(direct_ref_id)
        .fetch_optional(&mut **tx)
        .await?;

        let source_tx_info: Option<(i64, i64)> = match direct_ref {
            Some((ref_owner, _, _)) if ref_owner != local_user_id => {
                Some((direct_ref_id, ref_owner))
            }
            Some((ref_owner, Some(prt), Some(prid)))
                if ref_owner == local_user_id && prt == "CashTransaction" =>
            {
                let parent_owner: Option<i64> =
                    sqlx::query_scalar("SELECT user_id FROM cash_transactions WHERE id = $1 LIMIT 1")
                        .bind(prid)
                        .fetch_optional(&mut **tx)
                        .await?;
                parent_owner
                    .filter(|&uid| uid != local_user_id)
                    .map(|uid| (prid, uid))
            }
            _ => None,
        };

        if let Some((source_tx_id, source_owner_id)) = source_tx_info {
            let friendship: Option<(i64, serde_json::Value)> = sqlx::query_as(
                "SELECT id, policies FROM friendships \
                 WHERE state = 'accepted' \
                   AND ((user_id = $1 AND friend_id = $2) OR (user_id = $2 AND friend_id = $1)) \
                 LIMIT 1",
            )
            .bind(local_user_id)
            .bind(source_owner_id)
            .fetch_optional(&mut **tx)
            .await?;
            if let Some((friendship_id, policies)) = friendship {
                let local_has_exchange_child: bool = sqlx::query_scalar(
                    "SELECT EXISTS ( \
                       SELECT 1 FROM cash_transactions \
                       WHERE user_id = $1 \
                         AND reference_transactable_type = 'CashTransaction' \
                         AND reference_transactable_id = $2 \
                         AND cash_transaction_type = 'Exchange' \
                     )",
                )
                .bind(local_user_id)
                .bind(local_tx_id)
                .fetch_one(&mut **tx)
                .await?;

                if local_has_exchange_child {
                    let source_parent: Option<(i64, i64, i64, i32, i32, Option<String>)> =
                        sqlx::query_as(
                            "SELECT id, user_id, context_id, cash_installments_count, \
                                    price, cash_transaction_type \
                             FROM cash_transactions \
                             WHERE id = $1 AND user_id = $2 \
                             LIMIT 1",
                        )
                        .bind(source_tx_id)
                        .bind(source_owner_id)
                        .fetch_optional(&mut **tx)
                        .await?;
                    if let Some((ct_id, ct_user, ct_ctx, ct_count, ct_price, ct_type)) =
                        source_parent
                    {
                        return Ok(Some(SharedCounterpartInfo {
                            counterpart_tx_id: ct_id,
                            counterpart_user_id: ct_user,
                            counterpart_context_id: ct_ctx,
                            counterpart_count: ct_count,
                            counterpart_price_sign: if ct_price < 0 { -1 } else { 1 },
                            counterpart_type: ct_type,
                            friendship_id,
                            friendship_policies: policies,
                            local_description,
                            local_count,
                        }));
                    }
                } else {
                    let source_return: Option<(i64, i64, i64, i32, i32, Option<String>)> =
                        sqlx::query_as(
                            "SELECT ct.id, ct.user_id, ct.context_id, ct.cash_installments_count, \
                                    ct.price, ct.cash_transaction_type \
                             FROM entity_transactions et \
                             INNER JOIN entities e ON e.id = et.entity_id \
                             INNER JOIN exchanges ex ON ex.entity_transaction_id = et.id \
                             INNER JOIN cash_transactions ct ON ct.id = ex.cash_transaction_id \
                             WHERE et.transactable_type = 'CashTransaction' \
                               AND et.transactable_id = $1 \
                               AND e.friendship_id = $2 \
                               AND ct.cash_transaction_type = 'Exchange' \
                             ORDER BY ct.id ASC LIMIT 1",
                        )
                        .bind(source_tx_id)
                        .bind(friendship_id)
                        .fetch_optional(&mut **tx)
                        .await?;
                    if let Some((ct_id, ct_user, ct_ctx, ct_count, ct_price, ct_type)) =
                        source_return
                    {
                        return Ok(Some(SharedCounterpartInfo {
                            counterpart_tx_id: ct_id,
                            counterpart_user_id: ct_user,
                            counterpart_context_id: ct_ctx,
                            counterpart_count: ct_count,
                            counterpart_price_sign: if ct_price < 0 { -1 } else { 1 },
                            counterpart_type: ct_type,
                            friendship_id,
                            friendship_policies: policies,
                            local_description,
                            local_count,
                        }));
                    }
                }
            }
        }
    }

    // Case D: sender's loan parent EXCHANGE -> recipient's mirrored loan parent (which has its own Exchange child).
    if local_type.is_none() && ref_id.is_none() {
        let sender_friendship: Option<(i64, i64, i64, serde_json::Value)> = sqlx::query_as(
            "SELECT DISTINCT f.id, f.user_id, f.friend_id, f.policies \
             FROM entity_transactions et \
             INNER JOIN entities e ON e.id = et.entity_id \
             INNER JOIN friendships f ON f.id = e.friendship_id \
             WHERE et.transactable_type = 'CashTransaction' \
               AND et.transactable_id = $1 \
               AND et.is_payer = true \
               AND f.state = 'accepted' \
             LIMIT 1",
        )
        .bind(local_tx_id)
        .fetch_optional(&mut **tx)
        .await?;

        if let Some((friendship_id, f_user_id, f_friend_id, policies)) = sender_friendship {
            let friend_id = if f_user_id == local_user_id {
                f_friend_id
            } else {
                f_user_id
            };
            let friend_ctx_id: Option<i64> = if let Some(sk) = scenario_key.as_deref() {
                sqlx::query_scalar(
                    "SELECT id FROM contexts WHERE user_id = $1 AND scenario_key::text = $2 LIMIT 1",
                )
                .bind(friend_id)
                .bind(sk)
                .fetch_optional(&mut **tx)
                .await?
            } else {
                sqlx::query_scalar(
                    "SELECT id FROM contexts WHERE user_id = $1 AND main = true LIMIT 1",
                )
                .bind(friend_id)
                .fetch_optional(&mut **tx)
                .await?
            };
            if let Some(f_ctx) = friend_ctx_id {
                let friend_root: Option<(i64, i32, i32, Option<String>)> = sqlx::query_as(
                    "SELECT ct.id, ct.cash_installments_count, ct.price, ct.cash_transaction_type \
                     FROM cash_transactions ct \
                     WHERE ct.user_id = $1 AND ct.context_id = $2 \
                       AND ct.reference_transactable_type = 'CashTransaction' \
                       AND ct.reference_transactable_id = $3 \
                       AND EXISTS ( \
                         SELECT 1 FROM cash_transactions ch \
                         WHERE ch.user_id = $1 AND ch.context_id = $2 \
                           AND ch.reference_transactable_type = 'CashTransaction' \
                           AND ch.reference_transactable_id = ct.id \
                           AND ch.cash_transaction_type = 'Exchange' \
                       ) \
                     LIMIT 1",
                )
                .bind(friend_id)
                .bind(f_ctx)
                .bind(local_tx_id)
                .fetch_optional(&mut **tx)
                .await?;
                if let Some((ct_id, ct_count, ct_price, ct_type)) = friend_root {
                    return Ok(Some(SharedCounterpartInfo {
                        counterpart_tx_id: ct_id,
                        counterpart_user_id: friend_id,
                        counterpart_context_id: f_ctx,
                        counterpart_count: ct_count,
                        counterpart_price_sign: if ct_price < 0 { -1 } else { 1 },
                        counterpart_type: ct_type,
                        friendship_id,
                        friendship_policies: policies,
                        local_description,
                        local_count,
                    }));
                }
            }
        }
    }

    Ok(None)
}

async fn sync_shared_cash_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor_id: i64,
    actor_context_id: i64,
    local_tx_id: i64,
    changed_numbers: &[i32],
    op_id: uuid::Uuid,
    force_structure_update: bool,
) -> Result<(), DbError> {
    let Some(cp) = resolve_shared_counterpart_tx(tx, local_tx_id, actor_id).await? else {
        return Ok(());
    };

    let local_rows: Vec<(i32, NaiveDateTime, i32, i32, i32, bool)> = sqlx::query_as(
        "SELECT number, date, month, year, price, COALESCE(paid, false) \
         FROM installments \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 \
         ORDER BY number ASC, date ASC, id ASC",
    )
    .bind(local_tx_id)
    .fetch_all(&mut **tx)
    .await?;
    let actual_local_count = i32::try_from(local_rows.len()).unwrap_or(cp.local_count);

    if force_structure_update || actual_local_count != cp.counterpart_count {
        let mirrored: Vec<(i32, NaiveDateTime, i32, i32, i32, bool)> = local_rows
            .into_iter()
            .map(|(num, dt, m, y, price, paid)| {
                (num, dt, m, y, price.abs() * cp.counterpart_price_sign, paid)
            })
            .collect();
        emit_shared_structure_update_notification_tx(
            tx,
            &SharedStructureUpdateParams {
                sender_id: actor_id,
                sender_context_id: actor_context_id,
                receiver_id: cp.counterpart_user_id,
                receiver_context_id: cp.counterpart_context_id,
                friendship_id: cp.friendship_id,
                friendship_policies: &cp.friendship_policies,
                reference_transactable_type: "CashTransaction",
                reference_transactable_id: local_tx_id,
                target_cash_transaction_id: cp.counterpart_tx_id,
                description: &cp.local_description,
                installments: &mirrored,
                op_id,
            },
        )
        .await?;
        return Ok(());
    }

    let mut updated_any = false;
    for (num, dt, m, y, _, paid) in &local_rows {
        if !changed_numbers.contains(num) {
            continue;
        }
        let res = sqlx::query(
            "UPDATE installments SET paid = $1, date = $2, month = $3, year = $4, updated_at = NOW() \
             WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $5 AND number = $6",
        )
        .bind(paid)
        .bind(dt)
        .bind(m)
        .bind(y)
        .bind(cp.counterpart_tx_id)
        .bind(num)
        .execute(&mut **tx)
        .await?;
        if res.rows_affected() > 0 {
            updated_any = true;
            emit_paid_state_sync_notification_tx(
                tx,
                &PaidStateSyncNotificationParams {
                    sender_id: actor_id,
                    sender_context_id: actor_context_id,
                    receiver_id: cp.counterpart_user_id,
                    friendship_id: cp.friendship_id,
                    reference_transactable_type: "CashTransaction",
                    reference_transactable_id: local_tx_id,
                    description: &cp.local_description,
                    installment_number: *num,
                    installments_count: actual_local_count,
                    date: *dt,
                    paid: *paid,
                },
            )
            .await?;
        }
    }

    if updated_any {
        sync_cash_tx_paid_state_tx(tx, cp.counterpart_tx_id, cp.counterpart_type.as_deref())
            .await?;
        recalculate_context_balances_tx(tx, cp.counterpart_context_id).await?;
    }

    Ok(())
}

async fn split_cash_installment_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    target: &BulkCashInstallmentRow,
    payment_date: NaiveDate,
    remainder: i32,
) -> Result<(), DbError> {
    let target_brt_date = to_brasilia(utc_from_naive(target.date)).date_naive();
    let new_date = if target_brt_date > payment_date {
        target_brt_date
    } else {
        target_brt_date + chrono::Duration::days(1)
    };
    let new_ts = brasilia_naive_to_utc_naive(
        new_date.and_hms_opt(0, 0, 0).unwrap_or_else(|| target_brt_date.and_hms_opt(0, 0, 0).unwrap_or_default()),
    );
    let new_month = i32::try_from(new_date.month()).unwrap_or(1);
    let new_year = new_date.year();

    sqlx::query(
        "UPDATE installments SET number = number + 1, updated_at = NOW() \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 AND number > $2",
    )
    .bind(target.cash_transaction_id)
    .bind(target.number)
    .execute(&mut **tx)
    .await?;

    let next_count = target.cash_installments_count.unwrap_or(1) + 1;
    sqlx::query(
        "INSERT INTO installments \
            (installment_type, cash_transaction_id, number, date, month, year, \
             starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES \
            ('CashInstallment', $1, $2, $3, $4, $5, $6, $6, false, $7, NOW(), NOW())",
    )
    .bind(target.cash_transaction_id)
    .bind(target.number + 1)
    .bind(new_ts)
    .bind(new_month)
    .bind(new_year)
    .bind(remainder)
    .bind(next_count)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "UPDATE installments SET cash_installments_count = $1, updated_at = NOW() \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $2",
    )
    .bind(next_count)
    .bind(target.cash_transaction_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query("UPDATE cash_transactions SET cash_installments_count = $1, updated_at = NOW() WHERE id = $2")
        .bind(next_count)
        .bind(target.cash_transaction_id)
        .execute(&mut **tx)
        .await?;

    if target.cash_transaction_type.as_deref() == Some("Exchange") {
        sync_exchange_projection_back_to_source_tx(tx, target.cash_transaction_id).await?;
    }

    Ok(())
}

async fn apply_partial_pay_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    rows: &[BulkCashInstallmentRow],
    owned_ids: &[i64],
    total_cents: i64,
    paid_total: i64,
    payment_dt: NaiveDateTime,
    split_installment_id: Option<i64>,
) -> Result<Result<(), CashTxError>, DbError> {
    let payment_date = payment_dt.date();
    let pay_year = payment_date.year();
    let pay_month = i32::try_from(payment_date.month()).unwrap_or(1);
    let target_id = split_installment_id.unwrap_or(rows[0].id);
    let Some(target) = rows.iter().find(|r| r.id == target_id) else {
        return Ok(Err(CashTxError::InvalidBulkSelection));
    };
    let target_price = i64::from(target.price);
    let other_sum = total_cents - target_price;
    let paid_part = paid_total - other_sum;
    let remainder = target_price - paid_part;
    if paid_part == 0
        || remainder == 0
        || paid_part.signum() != target_price.signum()
        || remainder.signum() != target_price.signum()
    {
        return Ok(Err(CashTxError::InvalidBulkPartialPayment));
    }
    let Ok(paid_part_i32) = i32::try_from(paid_part) else {
        return Ok(Err(CashTxError::InvalidBulkPartialPayment));
    };
    let Ok(remainder_i32) = i32::try_from(remainder) else {
        return Ok(Err(CashTxError::InvalidBulkPartialPayment));
    };

    let other_ids: Vec<i64> = owned_ids.iter().copied().filter(|id| *id != target.id).collect();
    if !other_ids.is_empty() {
        sqlx::query(
            "UPDATE installments SET paid = true, date = $1, year = $2, month = $3, updated_at = NOW() \
             WHERE id = ANY($4)",
        )
        .bind(payment_dt)
        .bind(pay_year)
        .bind(pay_month)
        .bind(&other_ids)
        .execute(&mut **tx)
        .await?;
    }

    sqlx::query(
        "UPDATE installments SET price = $1, paid = true, date = $2, year = $3, month = $4, updated_at = NOW() \
         WHERE id = $5",
    )
    .bind(paid_part_i32)
    .bind(payment_dt)
    .bind(pay_year)
    .bind(pay_month)
    .bind(target.id)
    .execute(&mut **tx)
    .await?;

    split_cash_installment_tx(tx, target, payment_date, remainder_i32).await?;
    Ok(Ok(()))
}

pub async fn pay_multiple_cash_installments(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    installment_ids: &[i64],
    payment_dt: NaiveDateTime,
    price_cents: Option<i64>,
    split_installment_id: Option<i64>,
) -> Result<Result<usize, CashTxError>, DbError> {
    if installment_ids.is_empty() {
        return Ok(Err(CashTxError::InvalidBulkSelection));
    }

    let rows: Vec<BulkCashInstallmentRow> = sqlx::query_as(
        "SELECT i.id, i.cash_transaction_id, i.number, i.date, i.price, \
                i.cash_installments_count, ct.cash_transaction_type \
         FROM installments i \
         INNER JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         WHERE i.installment_type = 'CashInstallment' \
           AND ct.user_id = $1 AND ct.context_id = $2 AND i.id = ANY($3) \
         ORDER BY i.date ASC, i.id ASC",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(installment_ids)
    .fetch_all(pool)
    .await?;

    if rows.is_empty() {
        return Ok(Err(CashTxError::InvalidBulkSelection));
    }

    let total_cents: i64 = rows.iter().map(|r| i64::from(r.price)).sum();
    let pay_year = payment_dt.year();
    let pay_month = i32::try_from(payment_dt.month()).unwrap_or(1);

    let mut tx = pool.begin().await?;
    let owned_ids: Vec<i64> = rows.iter().map(|r| r.id).collect();

    if price_cents.is_none() || price_cents == Some(total_cents) {
        sqlx::query(
            "UPDATE installments SET paid = true, date = $1, year = $2, month = $3, updated_at = NOW() \
             WHERE id = ANY($4)",
        )
        .bind(payment_dt)
        .bind(pay_year)
        .bind(pay_month)
        .bind(&owned_ids)
        .execute(&mut *tx)
        .await?;
    } else if let Some(paid_total) = price_cents
        && let Err(err) = apply_partial_pay_tx(
            &mut tx,
            &rows,
            &owned_ids,
            total_cents,
            paid_total,
            payment_dt,
            split_installment_id,
        )
        .await?
    {
        return Ok(Err(err));
    }

    let op = begin_audit_operation_tx(
        &mut tx,
        BeginAuditOperationInput {
            actor_id: Some(user_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::Web,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({
                "action": "pay_multiple_cash_installments",
                "installment_ids": owned_ids,
            }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    let mut changed_by_tx: HashMap<i64, (Option<String>, Vec<i32>)> = HashMap::new();
    for row in &rows {
        let entry = changed_by_tx
            .entry(row.cash_transaction_id)
            .or_insert_with(|| (row.cash_transaction_type.clone(), Vec::new()));
        if !entry.1.contains(&row.number) {
            entry.1.push(row.number);
        }
    }

    for (cash_tx_id, (tx_type, changed_nums)) in &changed_by_tx {
        sync_cash_tx_paid_state_tx(&mut tx, *cash_tx_id, tx_type.as_deref()).await?;
        sync_shared_cash_installments_tx(
            &mut tx,
            user_id,
            context_id,
            *cash_tx_id,
            changed_nums,
            op.id,
            false,
        )
        .await?;
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;
    Ok(Ok(rows.len()))
}

pub async fn transfer_multiple_cash_installments(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    installment_ids: &[i64],
    reference_year: i32,
    reference_month: i32,
    new_ts: NaiveDateTime,
) -> Result<Result<usize, CashTxError>, DbError> {
    if installment_ids.is_empty() {
        return Ok(Err(CashTxError::InvalidBulkSelection));
    }
    if !(1..=12).contains(&reference_month) {
        return Ok(Err(CashTxError::InvalidBulkDate));
    }

    let mut tx = pool.begin().await?;
    let res = sqlx::query(
        "UPDATE installments i SET date = $1, year = $2, month = $3, updated_at = NOW() \
         FROM cash_transactions ct \
         WHERE i.cash_transaction_id = ct.id \
           AND i.installment_type = 'CashInstallment' \
           AND ct.user_id = $4 AND ct.context_id = $5 AND i.id = ANY($6)",
    )
    .bind(new_ts)
    .bind(reference_year)
    .bind(reference_month)
    .bind(user_id)
    .bind(context_id)
    .bind(installment_ids)
    .execute(&mut *tx)
    .await?;

    if res.rows_affected() == 0 {
        return Ok(Err(CashTxError::InvalidBulkSelection));
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;
    Ok(Ok(usize::try_from(res.rows_affected()).unwrap_or(0)))
}

#[allow(clippy::too_many_lines)]
pub async fn delete_cash_transaction(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    id: i64,
    historical_correction_confirmation: bool,
) -> Result<Option<Result<(), CashTxError>>, DbError> {
    let Some((parent, installments)) =
        find_cash_transaction_with_installments(pool, user_id, context_id, id).await?
    else {
        return Ok(None);
    };

    let snapshots: Vec<InstallmentSnapshot> = installments
        .iter()
        .map(|i| InstallmentSnapshot {
            date: i.date.date(),
            paid: i.paid.unwrap_or(false),
        })
        .collect();

    if !historical_correction_confirmation && !can_destroy_with_history(&snapshots, false) {
        return Ok(Some(Err(CashTxError::PaidHistoryDestroyForbidden)));
    }

    let mut tx = pool.begin().await?;
    let before_graph = snapshot_cash_tx_graph_tx(&mut tx, parent.id).await?;

    let child_exchange_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT id FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 \
           AND id <> $3 \
           AND ( \
             (reference_transactable_type = 'CashTransaction' AND reference_transactable_id = $3 AND cash_transaction_type = 'Exchange') \
             OR id IN ( \
               SELECT ex.cash_transaction_id \
               FROM exchanges ex \
               INNER JOIN entity_transactions et ON et.id = ex.entity_transaction_id \
               WHERE (et.transactable_type = 'CashTransaction' AND et.transactable_id = $3) \
                  OR (et.transactable_type = 'LineItem' AND et.transactable_id IN ( \
                      SELECT id FROM line_items WHERE transactable_type = 'CashTransaction' AND transactable_id = $3 \
                  )) \
             ) \
           )",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(parent.id)
    .fetch_all(&mut *tx)
    .await?;

    let mut all_cats = std::collections::BTreeSet::new();
    let mut all_ents = std::collections::BTreeSet::new();
    let mut all_banks = std::collections::BTreeSet::new();
    if let Some(bid) = parent.user_bank_account_id {
        all_banks.insert(bid);
    }
    let (p_cats, p_ents) =
        collect_tx_allocation_ids_tx(&mut tx, "CashTransaction", parent.id).await?;
    all_cats.extend(p_cats);
    all_ents.extend(p_ents);

    for &cid in &child_exchange_ids {
        let (c_cats, c_ents) = collect_tx_allocation_ids_tx(&mut tx, "CashTransaction", cid).await?;
        all_cats.extend(c_cats);
        all_ents.extend(c_ents);
        let c_bank: Option<i64> = sqlx::query_scalar(
            "SELECT user_bank_account_id FROM cash_transactions WHERE id = $1 AND user_id = $2",
        )
        .bind(cid)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
        if let Some(bid) = c_bank {
            all_banks.insert(bid);
        }
    }

    let mut target_tx_ids = child_exchange_ids.clone();
    target_tx_ids.push(parent.id);

    sqlx::query(
        "DELETE FROM exchanges \
         WHERE cash_transaction_id = ANY($1) \
            OR entity_transaction_id IN ( \
              SELECT id FROM entity_transactions \
              WHERE (transactable_type = 'CashTransaction' AND transactable_id = ANY($1)) \
                 OR (transactable_type = 'LineItem' AND transactable_id IN ( \
                     SELECT id FROM line_items WHERE transactable_type = 'CashTransaction' AND transactable_id = ANY($1) \
                 )) \
            )",
    )
    .bind(&target_tx_ids)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "DELETE FROM category_transactions \
         WHERE transactable_type = 'LineItem' \
           AND transactable_id IN (SELECT id FROM line_items WHERE transactable_type = 'CashTransaction' AND transactable_id = $1)",
    )
    .bind(parent.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "DELETE FROM entity_transactions \
         WHERE transactable_type = 'LineItem' \
           AND transactable_id IN (SELECT id FROM line_items WHERE transactable_type = 'CashTransaction' AND transactable_id = $1)",
    )
    .bind(parent.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "DELETE FROM line_items WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(parent.id)
    .execute(&mut *tx)
    .await?;

    for &cid in &child_exchange_ids {
        sqlx::query(
            "DELETE FROM category_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
        )
        .bind(cid)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "DELETE FROM entity_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
        )
        .bind(cid)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
        )
        .bind(cid)
        .execute(&mut *tx)
        .await?;

        sqlx::query("DELETE FROM cash_transactions WHERE id = $1 AND user_id = $2")
            .bind(cid)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
    }

    sqlx::query(
        "DELETE FROM category_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(parent.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "DELETE FROM entity_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(parent.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
    )
    .bind(parent.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM cash_transactions WHERE id = $1 AND user_id = $2")
        .bind(parent.id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    let before_cats: Vec<i64> = all_cats.into_iter().collect();
    let before_ents: Vec<i64> = all_ents.into_iter().collect();
    recalculate_context_balances_tx(&mut tx, context_id).await?;
    sync_category_and_entity_rollups_tx(&mut tx, user_id, &before_cats, &before_ents).await?;
    for bid in all_banks {
        sync_user_bank_account_counters_tx(&mut tx, bid).await?;
    }
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "delete_cash_transaction",
        &before_graph,
        &[],
    )
    .await?;
    tx.commit().await?;

    Ok(Some(Ok(())))
}

#[derive(Debug, Clone, FromRow)]
struct BalanceLedgerRow {
    id: i64,
    price: i32,
    year: i32,
    month: i32,
    date: NaiveDateTime,
    cash_transaction_type: Option<String>,
    is_budget: bool,
}

pub async fn recalculate_context_balances_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context_id: i64,
) -> Result<(), DbError> {
    let mut rows = sqlx::query_as::<_, BalanceLedgerRow>(
        "SELECT i.id, i.price, i.year, i.month, i.date, ct.cash_transaction_type, false AS is_budget \
         FROM installments i \
         JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         WHERE i.installment_type = 'CashInstallment' AND ct.context_id = $1 \
         UNION ALL \
         SELECT b.id, b.remaining_value AS price, b.year, b.month, \
                make_timestamp(b.year, b.month, 1, 0, 0, 0) AS date, \
                'Budget' AS cash_transaction_type, true AS is_budget \
         FROM budgets b \
         WHERE b.context_id = $1 AND b.active = true",
    )
    .bind(context_id)
    .fetch_all(&mut **tx)
    .await?;

    rows.sort_by_key(|r| {
        let kind_rank = match r.cash_transaction_type.as_deref() {
            Some("Investment") => 0_i32,
            Some("Budget") => 2_i32,
            _ => 1_i32,
        };
        (
            r.year,
            r.month,
            kind_rank,
            r.date,
            -i64::from(r.price),
            r.id,
        )
    });

    let mut running = Cents::ZERO;
    for (idx, row) in rows.into_iter().enumerate() {
        running = running
            .checked_add(Cents::from(row.price))
            .map_err(|_| DbError::InvalidPoolSetting {
                detail: "running balance overflow",
            })?;
        let balance_i32 = running.to_i32_checked().map_err(|_| DbError::InvalidPoolSetting {
            detail: "running balance overflow",
        })?;
        let order_i32 = i32::try_from(idx).unwrap_or(i32::MAX);

        if row.is_budget {
            sqlx::query("UPDATE budgets SET order_id = $1, balance = $2 WHERE id = $3")
                .bind(order_i32)
                .bind(balance_i32)
                .bind(row.id)
                .execute(&mut **tx)
                .await?;
        } else {
            sqlx::query("UPDATE installments SET order_id = $1, balance = $2 WHERE id = $3")
                .bind(order_i32)
                .bind(balance_i32)
                .bind(row.id)
                .execute(&mut **tx)
                .await?;
        }
    }

    Ok(())
}

fn cash_installment_order_clause(sort: Option<&str>, direction: Option<&str>) -> &'static str {
    let desc = matches!(direction, Some(d) if d.eq_ignore_ascii_case("desc"));
    match (sort.unwrap_or("cash_installment_date"), desc) {
        ("cash_transaction_date" | "transaction_date", true) => {
            "ORDER BY i.year DESC, i.month DESC, CASE WHEN ct.cash_transaction_type = 'Investment' THEN 0 ELSE 1 END ASC, ct.date DESC, i.id DESC"
        }
        ("cash_transaction_date" | "transaction_date", false) => {
            "ORDER BY i.year ASC, i.month ASC, CASE WHEN ct.cash_transaction_type = 'Investment' THEN 0 ELSE 1 END ASC, ct.date ASC, i.id ASC"
        }
        ("description", true) => {
            "ORDER BY CASE WHEN ct.cash_transaction_type = 'Investment' THEN 0 ELSE 1 END ASC, LOWER(ct.description) DESC, i.date DESC, i.id DESC"
        }
        ("description", false) => {
            "ORDER BY CASE WHEN ct.cash_transaction_type = 'Investment' THEN 0 ELSE 1 END ASC, LOWER(ct.description) ASC, i.date ASC, i.id ASC"
        }
        ("price", true) => {
            "ORDER BY CASE WHEN ct.cash_transaction_type = 'Investment' THEN 0 ELSE 1 END ASC, i.price DESC, i.date DESC, i.id DESC"
        }
        ("price", false) => {
            "ORDER BY CASE WHEN ct.cash_transaction_type = 'Investment' THEN 0 ELSE 1 END ASC, i.price ASC, i.date ASC, i.id ASC"
        }
        (_, true) => {
            "ORDER BY i.year DESC, i.month DESC, CASE WHEN ct.cash_transaction_type = 'Investment' THEN 0 ELSE 1 END ASC, i.date DESC, i.order_id DESC NULLS LAST, i.id DESC"
        }
        (_, false) => {
            "ORDER BY i.year ASC, i.month ASC, CASE WHEN ct.cash_transaction_type = 'Investment' THEN 0 ELSE 1 END ASC, i.date ASC, i.order_id ASC NULLS LAST, i.id ASC"
        }
    }
}

fn compute_cash_default_month_year(
    all_matching: &[CashInstallmentIndexRow],
    today: NaiveDate,
) -> Option<i32> {
    if all_matching.is_empty() {
        return None;
    }
    let today_my = today.year() * 100 + i32::try_from(today.month()).unwrap_or(1);
    if all_matching.iter().any(|r| r.year * 100 + r.month == today_my) {
        return Some(today_my);
    }
    let upcoming = all_matching
        .iter()
        .map(|r| r.year * 100 + r.month)
        .filter(|my| *my >= today_my)
        .min();
    if upcoming.is_some() {
        return upcoming;
    }
    all_matching.iter().map(|r| r.year * 100 + r.month).max()
}

fn build_cash_period_summary(
    all_matching: &[CashInstallmentIndexRow],
    filter: &CashInstallmentIndexFilter,
    today: NaiveDate,
) -> (Vec<MonthYearCount>, Vec<i32>, Option<i32>, Vec<i32>) {
    let mut counts_map: BTreeMap<i32, MonthYearCount> = BTreeMap::new();
    let mut years_set: BTreeSet<i32> = BTreeSet::new();
    for row in all_matching {
        let my = row.year * 100 + row.month;
        years_set.insert(row.year);
        let entry = counts_map.entry(my).or_insert(MonthYearCount {
            year: row.year,
            month: row.month,
            month_year: my,
            count: 0,
            total_cents: Cents::ZERO,
        });
        entry.count += 1;
        entry.total_cents = Cents::new(entry.total_cents.as_i64() + i64::from(row.price));
    }

    let default_month_year = compute_cash_default_month_year(all_matching, today);
    let mut active_month_years = if filter.all_month_years {
        Vec::new()
    } else if !filter.month_years.is_empty() {
        filter.month_years.clone()
    } else if filter.year.is_some() || filter.month.is_some() {
        Vec::new()
    } else {
        default_month_year.into_iter().collect()
    };
    active_month_years.sort_unstable();
    active_month_years.dedup();

    (
        counts_map.into_values().collect(),
        years_set.into_iter().collect(),
        default_month_year,
        active_month_years,
    )
}

fn cash_installment_index_sql(order_clause: &str) -> String {
    format!(
        "SELECT i.id AS installment_id, ct.id AS cash_transaction_id, ct.user_bank_account_id, \
                uba.user_bank_account_name, ct.user_card_id, ct.cash_transaction_type, \
                ct.description, ct.comment, i.date AS installment_date, ct.date AS transaction_date, \
                i.month, i.year, i.number, ct.cash_installments_count, \
                i.price, ct.price AS transaction_price, COALESCE(i.balance, 0) AS balance, \
                COALESCE(i.paid, false) AS paid, COALESCE(ct.paid, false) AS transaction_paid, \
                i.order_id, ct.investment_type_id, \
                (ct.cash_transaction_type IS NULL AND ct.reference_transactable_id IS NULL AND ct.investment_type_id IS NULL) AS can_be_destroyed \
         FROM installments i \
         INNER JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         LEFT JOIN user_bank_accounts uba ON uba.id = ct.user_bank_account_id \
         WHERE i.installment_type = 'CashInstallment' \
           AND ct.user_id = $1 AND ct.context_id = $2 \
           AND ($3::bigint IS NULL OR ct.user_bank_account_id = $3) \
           AND ($4::text IS NULL OR ( \
             ($4 = 'paid' AND COALESCE(i.paid, false) = true) \
             OR ($4 IN ('unpaid', 'pending') AND COALESCE(i.paid, false) = false) \
             OR ($4 = 'overdue' AND COALESCE(i.paid, false) = false AND i.date::date < $17) \
           )) \
           AND ($5::text IS NULL OR unaccent(ct.description) ILIKE unaccent($5) OR unaccent(COALESCE(ct.comment, '')) ILIKE unaccent($5)) \
           AND ($6::bigint[] IS NULL OR EXISTS ( \
             SELECT 1 FROM category_transactions ctx \
             LEFT JOIN categories cat ON cat.id = ctx.category_id \
             LEFT JOIN line_items li_cat ON ctx.transactable_type = 'LineItem' AND ctx.transactable_id = li_cat.id \
             WHERE ((ctx.transactable_type = 'CashTransaction' AND ctx.transactable_id = ct.id) \
                    OR (li_cat.transactable_type = 'CashTransaction' AND li_cat.transactable_id = ct.id)) \
               AND (ctx.category_id = ANY($6) OR cat.parent_category_id = ANY($6)) \
           )) \
           AND ($7::bigint[] IS NULL OR EXISTS ( \
             SELECT 1 FROM entity_transactions etx \
             LEFT JOIN line_items li_ent ON etx.transactable_type = 'LineItem' AND etx.transactable_id = li_ent.id \
             WHERE ((etx.transactable_type = 'CashTransaction' AND etx.transactable_id = ct.id) \
                    OR (li_ent.transactable_type = 'CashTransaction' AND li_ent.transactable_id = ct.id)) \
               AND etx.entity_id = ANY($7) \
           )) \
           AND ($8::integer IS NULL OR ct.price >= $8) \
           AND ($9::integer IS NULL OR ct.price <= $9) \
           AND ($10::integer IS NULL OR i.price >= $10) \
           AND ($11::integer IS NULL OR i.price <= $11) \
           AND ($12::integer IS NULL OR ct.cash_installments_count >= $12) \
           AND ($13::integer IS NULL OR ct.cash_installments_count <= $13) \
           AND ($14::date IS NULL OR i.date::date >= $14) \
           AND ($15::date IS NULL OR i.date::date <= $15) \
           AND ($16::text IS NULL OR ( \
             ($16 = 'bound' AND EXISTS ( \
               SELECT 1 FROM entity_transactions etb \
               LEFT JOIN line_items li_b ON etb.transactable_type = 'LineItem' AND etb.transactable_id = li_b.id \
               WHERE ((etb.transactable_type = 'CashTransaction' AND etb.transactable_id = ct.id) \
                      OR (li_b.transactable_type = 'CashTransaction' AND li_b.transactable_id = ct.id)) \
                 AND etb.exchanges_count > 0 \
             )) \
             OR ($16 = 'unbound' AND NOT EXISTS ( \
               SELECT 1 FROM entity_transactions etb \
               LEFT JOIN line_items li_b ON etb.transactable_type = 'LineItem' AND etb.transactable_id = li_b.id \
               WHERE ((etb.transactable_type = 'CashTransaction' AND etb.transactable_id = ct.id) \
                      OR (li_b.transactable_type = 'CashTransaction' AND li_b.transactable_id = ct.id)) \
                 AND etb.exchanges_count > 0 \
             )) \
           )) \
         {order_clause}"
    )
}

async fn query_matching_cash_installments(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    filter: &CashInstallmentIndexFilter,
    sort_order: &str,
    today: NaiveDate,
) -> Result<Vec<CashInstallmentIndexRow>, DbError> {
    let search_pattern = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let cat_filter: Option<&[i64]> = (!filter.category_ids.is_empty()).then_some(&filter.category_ids);
    let ent_filter: Option<&[i64]> = (!filter.entity_ids.is_empty()).then_some(&filter.entity_ids);
    let from_ct_price = filter.from_ct_price.and_then(|c| cents_to_pg(c).ok());
    let to_ct_price = filter.to_ct_price.and_then(|c| cents_to_pg(c).ok());
    let from_price = filter.from_price.and_then(|c| cents_to_pg(c).ok());
    let to_price = filter.to_price.and_then(|c| cents_to_pg(c).ok());
    let paid_state = filter
        .paid_state
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(str::to_ascii_lowercase);
    let exchange_bound = filter
        .exchange_bound_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(str::to_ascii_lowercase);
    let order_clause = cash_installment_order_clause(Some(sort_order), filter.direction.as_deref());
    let sql = cash_installment_index_sql(order_clause);

    sqlx::query_as::<_, CashInstallmentIndexRow>(&sql)
        .bind(user_id)
        .bind(context_id)
        .bind(filter.user_bank_account_id)
        .bind(paid_state)
        .bind(search_pattern)
        .bind(cat_filter)
        .bind(ent_filter)
        .bind(from_ct_price)
        .bind(to_ct_price)
        .bind(from_price)
        .bind(to_price)
        .bind(filter.from_installments_count)
        .bind(filter.to_installments_count)
        .bind(filter.from_date)
        .bind(filter.to_date)
        .bind(exchange_bound)
        .bind(today)
        .fetch_all(pool)
        .await
        .map_err(DbError::from)
}

/// Query Cash installments grouped for `C1` (`cash_transactions#index`) with period counts, profile sort preference, and composite extras.
pub async fn list_cash_installment_index(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    filter: &CashInstallmentIndexFilter,
) -> Result<CashInstallmentIndexResult, DbError> {
    let pref_sort: Option<String> = sqlx::query_scalar(
        "SELECT default_cash_transaction_date_order FROM user_preferences WHERE user_id = $1 LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    let default_sort_order = pref_sort.unwrap_or_else(|| "cash_installment_date".to_owned());
    let effective_sort = filter
        .sort
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&default_sort_order);

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    let all_matching =
        query_matching_cash_installments(pool, user_id, context_id, filter, effective_sort, today)
            .await?;

    let (month_year_counts, available_years, default_month_year, active_month_years) =
        build_cash_period_summary(&all_matching, filter, today);
    let month_year_set: BTreeSet<i32> = active_month_years.iter().copied().collect();

    let visible_rows: Vec<CashInstallmentIndexRow> = all_matching
        .into_iter()
        .filter(|row| {
            let my = row.year * 100 + row.month;
            if filter.all_month_years {
                return true;
            }
            if !month_year_set.is_empty() {
                return month_year_set.contains(&my);
            }
            if let Some(m) = filter.month {
                if row.month != m {
                    return false;
                }
                if let Some(y) = filter.year {
                    return row.year == y;
                }
            } else if let Some(y) = filter.year {
                return row.year == y;
            }
            true
        })
        .collect();

    let total_filtered_cents = Cents::new(visible_rows.iter().map(|r| i64::from(r.price)).sum());
    let tx_ids: Vec<i64> = visible_rows
        .iter()
        .map(|r| r.cash_transaction_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let (categories_by_tx, entities_by_tx) =
        fetch_allocations_for_tx_ids(pool, "CashTransaction", &tx_ids).await?;
    let (line_items_by_tx, attachments_count_by_tx) =
        fetch_line_items_and_attachments_for_tx_ids(pool, "CashTransaction", &tx_ids).await?;

    Ok(CashInstallmentIndexResult {
        rows: visible_rows,
        categories_by_tx,
        entities_by_tx,
        line_items_by_tx,
        attachments_count_by_tx,
        month_year_counts,
        available_years,
        default_month_year,
        active_month_years,
        default_sort_order,
        total_filtered_cents,
    })
}

#[derive(Debug, Clone, Default)]
pub struct CashTransactionLinksRecord {
    pub subscription: Option<crate::repos::card_transactions::LinkedRecordRef>,
    pub reference: Option<crate::repos::card_transactions::TypedLinkedRecordRef>,
    pub piggy_bank_return: Option<crate::repos::card_transactions::LinkedRecordRef>,
    pub piggy_bank_contributions: Vec<crate::repos::card_transactions::LinkedRecordRef>,
    pub descendants: Vec<crate::repos::card_transactions::TypedLinkedRecordRef>,
}

#[derive(Debug, Clone, FromRow)]
struct CashTransactionLinkKeysRow {
    subscription_id: Option<i64>,
    reference_transactable_type: Option<String>,
    reference_transactable_id: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
struct ExchangeSourceRow {
    transactable_type: String,
    transactable_id: i64,
}

async fn resolve_typed_reference(
    pool: &PgPool,
    context_id: i64,
    ref_type: &str,
    ref_id: i64,
) -> Result<Option<crate::repos::card_transactions::TypedLinkedRecordRef>, DbError> {
    use crate::repos::card_transactions::{LinkedRecordRef, TypedLinkedRecordRef};

    let ref_sql = match ref_type {
        "CashTransaction" => {
            Some("SELECT id, description FROM cash_transactions WHERE id = $1 AND context_id = $2")
        }
        "CardTransaction" => {
            Some("SELECT id, description FROM card_transactions WHERE id = $1 AND context_id = $2")
        }
        "Budget" => Some("SELECT id, description FROM budgets WHERE id = $1 AND context_id = $2"),
        _ => None,
    };
    let Some(sql) = ref_sql else {
        return Ok(None);
    };
    let Some(found) = sqlx::query_as::<_, LinkedRecordRef>(sql)
        .bind(ref_id)
        .bind(context_id)
        .fetch_optional(pool)
        .await?
    else {
        return Ok(None);
    };
    Ok(Some(TypedLinkedRecordRef {
        record_type: ref_type.to_owned(),
        id: found.id,
        description: found.description,
    }))
}

async fn fetch_exchange_source_reference(
    pool: &PgPool,
    context_id: i64,
    cash_transaction_id: i64,
) -> Result<Option<crate::repos::card_transactions::TypedLinkedRecordRef>, DbError> {
    let Some(src) = sqlx::query_as::<_, ExchangeSourceRow>(
        "SELECT et.transactable_type, et.transactable_id \
         FROM exchanges e \
         JOIN entity_transactions et ON et.id = e.entity_transaction_id \
         WHERE e.cash_transaction_id = $1 \
         ORDER BY e.id ASC LIMIT 1",
    )
    .bind(cash_transaction_id)
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    resolve_typed_reference(pool, context_id, &src.transactable_type, src.transactable_id).await
}

pub async fn fetch_cash_transaction_links(
    pool: &PgPool,
    context_id: i64,
    cash_transaction_id: i64,
) -> Result<CashTransactionLinksRecord, DbError> {
    use crate::repos::card_transactions::{LinkedRecordRef, TypedLinkedRecordRef};

    let keys = sqlx::query_as::<_, CashTransactionLinkKeysRow>(
        "SELECT subscription_id, reference_transactable_type, reference_transactable_id \
         FROM cash_transactions WHERE id = $1 AND context_id = $2",
    )
    .bind(cash_transaction_id)
    .bind(context_id)
    .fetch_optional(pool)
    .await?;

    let mut links = CashTransactionLinksRecord::default();
    if let Some(keys) = keys {
        if let Some(sub_id) = keys.subscription_id {
            links.subscription = sqlx::query_as::<_, LinkedRecordRef>(
                "SELECT id, description FROM finance_subscriptions WHERE id = $1 AND context_id = $2",
            )
            .bind(sub_id)
            .bind(context_id)
            .fetch_optional(pool)
            .await?;
        }
        if let (Some(ref_type), Some(ref_id)) = (
            keys.reference_transactable_type.as_deref(),
            keys.reference_transactable_id,
        ) {
            links.reference =
                resolve_typed_reference(pool, context_id, ref_type, ref_id).await?;
        }
    }

    if links.reference.is_none() {
        links.reference =
            fetch_exchange_source_reference(pool, context_id, cash_transaction_id).await?;
    }

    links.piggy_bank_return = sqlx::query_as::<_, LinkedRecordRef>(
        "SELECT ct.id, ct.description \
         FROM piggy_banks pb \
         JOIN cash_transactions ct ON ct.id = pb.return_cash_transaction_id \
         WHERE pb.source_cash_transaction_id = $1 AND ct.context_id = $2 \
         LIMIT 1",
    )
    .bind(cash_transaction_id)
    .bind(context_id)
    .fetch_optional(pool)
    .await?;

    links.piggy_bank_contributions = sqlx::query_as::<_, LinkedRecordRef>(
        "SELECT ct.id, ct.description \
         FROM piggy_banks pb \
         JOIN cash_transactions ct ON ct.id = pb.source_cash_transaction_id \
         WHERE pb.return_cash_transaction_id = $1 AND ct.context_id = $2 \
         ORDER BY pb.created_at ASC, pb.id ASC",
    )
    .bind(cash_transaction_id)
    .bind(context_id)
    .fetch_all(pool)
    .await?;

    if let Some(ref ref_link) = links.reference
        && ref_link.record_type == "CashTransaction"
        && links
            .piggy_bank_contributions
            .iter()
            .any(|c| c.id == ref_link.id)
    {
        links.reference = None;
    }

    for table in ["card_transactions", "cash_transactions"] {
        let record_type = if table == "card_transactions" {
            "CardTransaction"
        } else {
            "CashTransaction"
        };
        let sql = format!(
            "SELECT id, description FROM {table} \
             WHERE context_id = $1 AND reference_transactable_type = 'CashTransaction' \
               AND reference_transactable_id = $2 \
             ORDER BY created_at ASC, id ASC"
        );
        for d in sqlx::query_as::<_, LinkedRecordRef>(&sql)
            .bind(context_id)
            .bind(cash_transaction_id)
            .fetch_all(pool)
            .await?
        {
            links.descendants.push(TypedLinkedRecordRef {
                record_type: record_type.to_owned(),
                id: d.id,
                description: d.description,
            });
        }
    }

    Ok(links)
}

#[derive(Debug, Clone, FromRow)]
pub struct PiggyBankValuationItemRecord {
    pub id: i64,
    pub description: Option<String>,
    pub date: NaiveDateTime,
    pub price: i32,
}

#[derive(Debug, Clone)]
pub struct PiggyBankReturnSummaryRecord {
    pub baseline_cents: i64,
    pub adjustments_cents: i64,
    pub valuations: Vec<PiggyBankValuationItemRecord>,
}

pub async fn fetch_piggy_bank_return_summary(
    pool: &PgPool,
    context_id: i64,
    cash_transaction_id: i64,
) -> Result<Option<PiggyBankReturnSummaryRecord>, DbError> {
    let (baseline_cents, contrib_count): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(pb.return_price), 0)::bigint, COUNT(pb.id)::bigint \
         FROM piggy_banks pb \
         JOIN cash_transactions ct ON ct.id = pb.return_cash_transaction_id \
         WHERE pb.return_cash_transaction_id = $1 AND ct.context_id = $2",
    )
    .bind(cash_transaction_id)
    .bind(context_id)
    .fetch_one(pool)
    .await?;

    let valuations = sqlx::query_as::<_, PiggyBankValuationItemRecord>(
        "SELECT id, description, date, price \
         FROM investments \
         WHERE context_id = $1 AND piggy_bank_return_cash_transaction_id = $2 \
         ORDER BY date DESC, id DESC",
    )
    .bind(context_id)
    .bind(cash_transaction_id)
    .fetch_all(pool)
    .await?;

    if contrib_count == 0 && valuations.is_empty() {
        return Ok(None);
    }

    let adjustments_cents: i64 = valuations.iter().map(|v| i64::from(v.price)).sum();

    Ok(Some(PiggyBankReturnSummaryRecord {
        baseline_cents,
        adjustments_cents,
        valuations,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_default_paid_and_unpaid_date_propagation() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        assert!(default_paid_for_date(
            NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(),
            None,
            today
        ));
        assert!(!default_paid_for_date(
            NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(),
            None,
            today
        ));
        assert!(!default_paid_for_date(
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            Some(false),
            today
        ));

        let installments = vec![
            CashInstallmentRecord {
                id: 1,
                cash_transaction_id: Some(10),
                number: 1,
                date: NaiveDate::from_ymd_opt(2026, 1, 10)
                    .unwrap()
                    .and_hms_opt(12, 0, 0)
                    .unwrap(),
                month: 1,
                year: 2026,
                starting_price: -500,
                price: -500,
                balance: None,
                paid: Some(true),
                order_id: None,
            },
            CashInstallmentRecord {
                id: 2,
                cash_transaction_id: Some(10),
                number: 2,
                date: NaiveDate::from_ymd_opt(2026, 2, 10)
                    .unwrap()
                    .and_hms_opt(12, 0, 0)
                    .unwrap(),
                month: 2,
                year: 2026,
                starting_price: -500,
                price: -500,
                balance: None,
                paid: Some(false),
                order_id: None,
            },
        ];

        let new_parent = NaiveDate::from_ymd_opt(2026, 2, 20).unwrap();
        let updates = compute_propagated_unpaid_dates(&installments, new_parent);
        assert_eq!(
            updates,
            vec![(2, NaiveDate::from_ymd_opt(2026, 3, 20).unwrap())]
        );
    }
}
