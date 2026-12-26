use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate, NaiveDateTime};
use finance_domain::{APP_TIMEZONE, Cents, TextColourMode, assess_contrast};
use sqlx::{FromRow, PgPool};
use thiserror::Error;

use crate::pool::DbError;
use crate::repos::audits::{
    GraphSnapshotItem, record_graph_diff_audit_tx, snapshot_cash_tx_graph_tx, snapshot_row_tx,
};
use crate::repos::card_transactions::MonthYearCount;
use crate::repos::cash_transactions::{
    collect_tx_allocation_ids_tx, recalculate_context_balances_tx, sync_cash_tx_rollups_tx,
    sync_category_and_entity_rollups_tx, sync_user_bank_account_counters_tx,
};
use crate::types::cents_to_pg;

#[derive(Debug, Clone, FromRow)]
pub struct InvestmentTypeRecord {
    pub id: i64,
    pub investment_type_name_fallback: String,
    pub investment_type_code: Option<String>,
    pub built_in: bool,
}

#[derive(Debug, Clone, FromRow)]
pub struct InvestmentIndexRow {
    pub id: i64,
    pub context_id: i64,
    pub description: Option<String>,
    pub date: NaiveDateTime,
    pub month: i32,
    pub year: i32,
    pub price: i32,
    pub user_bank_account_id: i64,
    pub user_bank_account_name: String,
    pub investment_type_id: i64,
    pub investment_type_name: String,
    pub investment_type_code: Option<String>,
    pub cash_transaction_id: Option<i64>,
    pub piggy_bank_return_cash_transaction_id: Option<i64>,
    pub piggy_bank_id: Option<i64>,
    pub piggy_bank_return_price: Option<i32>,
    pub piggy_bank_iof_exempt_on: Option<NaiveDate>,
}

#[derive(Debug, Clone, Default)]
pub struct InvestmentIndexFilter {
    pub search: Option<String>,
    pub user_bank_account_ids: Vec<i64>,
    pub investment_type_ids: Vec<i64>,
    pub month_years: Vec<i32>,
    pub all_month_years: bool,
    pub use_default_period: bool,
}

#[derive(Debug, Clone)]
pub struct InvestmentIndexResult {
    pub investments: Vec<InvestmentIndexRow>,
    pub month_year_counts: Vec<MonthYearCount>,
    pub available_years: Vec<i32>,
    pub default_month_year: Option<i32>,
    pub active_month_years: Vec<i32>,
    pub total_filtered_cents: Cents,
    pub investment_colour: String,
    pub investment_text_colour: String,
}

#[derive(Debug, Clone)]
pub struct CreateInvestmentInput {
    pub description: String,
    pub date: NaiveDate,
    pub price: Cents,
    pub user_bank_account_id: i64,
    pub investment_type_id: i64,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateInvestmentInput {
    pub description: Option<String>,
    pub date: Option<NaiveDate>,
    pub price: Option<Cents>,
    pub user_bank_account_id: Option<i64>,
    pub investment_type_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InvestmentError {
    #[error("investment bank account was not found")]
    BankAccountNotOwned,
    #[error("investment type was not found")]
    InvestmentTypeNotFound,
    #[error("invalid investment price")]
    InvalidPrice,
}

#[derive(Debug, FromRow)]
struct InvestmentCategoryColourRow {
    colour: String,
    text_colour_mode: String,
    text_colour: Option<String>,
}

pub async fn list_investment_types(pool: &PgPool) -> Result<Vec<InvestmentTypeRecord>, DbError> {
    sqlx::query_as::<_, InvestmentTypeRecord>(
        "SELECT id, investment_type_name_fallback, investment_type_code, built_in \
         FROM investment_types \
         ORDER BY built_in DESC, investment_type_name_fallback ASC, id ASC",
    )
    .fetch_all(pool)
    .await
    .map_err(DbError::from)
}

async fn resolve_investment_category_colours(
    pool: &PgPool,
    user_id: i64,
) -> Result<(String, String), DbError> {
    let row = sqlx::query_as::<_, InvestmentCategoryColourRow>(
        "SELECT colour, text_colour_mode, text_colour \
         FROM categories \
         WHERE user_id = $1 AND built_in = true AND category_name = 'INVESTMENT' \
         LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    let Some(cat) = row else {
        return Ok(("#0ea5e9".to_owned(), "#ffffff".to_owned()));
    };
    let mode = TextColourMode::parse(&cat.text_colour_mode).unwrap_or(TextColourMode::Automatic);
    let text_colour = assess_contrast(&cat.colour, mode, cat.text_colour.as_deref())
        .map_or_else(|_| "#ffffff".to_owned(), |a| a.foreground);
    Ok((cat.colour, text_colour))
}

fn build_investment_period_summary(
    rows: &[InvestmentIndexRow],
    filter: &InvestmentIndexFilter,
    today: NaiveDate,
) -> (Vec<MonthYearCount>, Vec<i32>, Option<i32>, Vec<i32>) {
    let mut counts: BTreeMap<i32, MonthYearCount> = BTreeMap::new();
    let mut years: BTreeSet<i32> = BTreeSet::new();

    for row in rows {
        let my = row.year * 100 + row.month;
        years.insert(row.year);
        let entry = counts.entry(my).or_insert(MonthYearCount {
            year: row.year,
            month: row.month,
            month_year: my,
            count: 0,
            total_cents: Cents::ZERO,
        });
        entry.count += 1;
        entry.total_cents = Cents::new(entry.total_cents.as_i64() + i64::from(row.price));
    }

    let today_my = today.year() * 100 + i32::try_from(today.month()).unwrap_or(1);
    let max_my = rows.iter().map(|r| r.year * 100 + r.month).max();
    let default_month_year = Some(max_my.map_or(today_my, |m| m.min(today_my)));

    let mut active = if filter.all_month_years {
        Vec::new()
    } else if !filter.month_years.is_empty() {
        filter.month_years.clone()
    } else if filter.use_default_period {
        default_month_year.into_iter().collect()
    } else {
        Vec::new()
    };
    active.sort_unstable();
    active.dedup();

    (
        counts.into_values().collect(),
        years.into_iter().collect(),
        default_month_year,
        active,
    )
}

pub async fn list_investments_index(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    filter: &InvestmentIndexFilter,
) -> Result<InvestmentIndexResult, DbError> {
    let search_pattern = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let account_filter =
        (!filter.user_bank_account_ids.is_empty()).then_some(&filter.user_bank_account_ids[..]);
    let type_filter =
        (!filter.investment_type_ids.is_empty()).then_some(&filter.investment_type_ids[..]);

    let all_matching = sqlx::query_as::<_, InvestmentIndexRow>(
        "SELECT i.id, i.context_id, i.description, i.date, i.month, i.year, i.price, \
                i.user_bank_account_id, uba.user_bank_account_name, \
                i.investment_type_id, it.investment_type_name_fallback AS investment_type_name, \
                it.investment_type_code, i.cash_transaction_id, \
                i.piggy_bank_return_cash_transaction_id, \
                pb.id AS piggy_bank_id, pb.return_price AS piggy_bank_return_price, \
                pb.iof_exempt_on AS piggy_bank_iof_exempt_on \
         FROM investments i \
         INNER JOIN user_bank_accounts uba ON uba.id = i.user_bank_account_id \
         INNER JOIN investment_types it ON it.id = i.investment_type_id \
         LEFT JOIN piggy_banks pb ON pb.return_cash_transaction_id = i.piggy_bank_return_cash_transaction_id \
         WHERE i.user_id = $1 AND i.context_id = $2 \
           AND ($3::text IS NULL OR COALESCE(i.description, '') ILIKE $3 OR uba.user_bank_account_name ILIKE $3) \
           AND ($4::bigint[] IS NULL OR i.user_bank_account_id = ANY($4)) \
           AND ($5::bigint[] IS NULL OR i.investment_type_id = ANY($5)) \
         ORDER BY i.date ASC, i.id ASC",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(search_pattern)
    .bind(account_filter)
    .bind(type_filter)
    .fetch_all(pool)
    .await?;

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    let (month_year_counts, available_years, default_month_year, active_month_years) =
        build_investment_period_summary(&all_matching, filter, today);
    let active_set: BTreeSet<i32> = active_month_years.iter().copied().collect();

    let visible: Vec<InvestmentIndexRow> = all_matching
        .into_iter()
        .filter(|row| {
            if filter.all_month_years || active_set.is_empty() {
                return true;
            }
            active_set.contains(&(row.year * 100 + row.month))
        })
        .collect();

    let total_filtered_cents = Cents::new(visible.iter().map(|r| i64::from(r.price)).sum());
    let (investment_colour, investment_text_colour) =
        resolve_investment_category_colours(pool, user_id).await?;

    Ok(InvestmentIndexResult {
        investments: visible,
        month_year_counts,
        available_years,
        default_month_year,
        active_month_years,
        total_filtered_cents,
        investment_colour,
        investment_text_colour,
    })
}

pub async fn find_investment(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    id: i64,
) -> Result<Option<InvestmentIndexRow>, DbError> {
    sqlx::query_as::<_, InvestmentIndexRow>(
        "SELECT i.id, i.context_id, i.description, i.date, i.month, i.year, i.price, \
                i.user_bank_account_id, uba.user_bank_account_name, \
                i.investment_type_id, it.investment_type_name_fallback AS investment_type_name, \
                it.investment_type_code, i.cash_transaction_id, \
                i.piggy_bank_return_cash_transaction_id, \
                pb.id AS piggy_bank_id, pb.return_price AS piggy_bank_return_price, \
                pb.iof_exempt_on AS piggy_bank_iof_exempt_on \
         FROM investments i \
         INNER JOIN user_bank_accounts uba ON uba.id = i.user_bank_account_id \
         INNER JOIN investment_types it ON it.id = i.investment_type_id \
         LEFT JOIN piggy_banks pb ON pb.return_cash_transaction_id = i.piggy_bank_return_cash_transaction_id \
         WHERE i.id = $1 AND i.user_id = $2 AND i.context_id = $3 \
         LIMIT 1",
    )
    .bind(id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(pool)
    .await
    .map_err(DbError::from)
}

async fn validate_investment_refs(
    pool: &PgPool,
    user_id: i64,
    user_bank_account_id: i64,
    investment_type_id: i64,
) -> Result<Option<InvestmentError>, DbError> {
    let bank_owned: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM user_bank_accounts WHERE id = $1 AND user_id = $2)",
    )
    .bind(user_bank_account_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    if !bank_owned {
        return Ok(Some(InvestmentError::BankAccountNotOwned));
    }

    let type_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM investment_types WHERE id = $1)")
            .bind(investment_type_id)
            .fetch_one(pool)
            .await?;
    if !type_exists {
        return Ok(Some(InvestmentError::InvestmentTypeNotFound));
    }

    Ok(None)
}

fn rollup_description(type_name: &str, bank_name: &str, year: i32, month: i32) -> String {
    const MONTHS: [&str; 12] = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let m_idx = usize::try_from(month.clamp(1, 12) - 1).unwrap_or(0);
    let yy = year.rem_euclid(100);
    format!(
        "{} {} {} <{yy:02}>",
        type_name.trim().to_uppercase(),
        bank_name.trim(),
        MONTHS[m_idx]
    )
}

#[allow(clippy::too_many_lines)]
async fn find_or_create_investment_rollup_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    user_bank_account_id: i64,
    investment_type_id: i64,
    year: i32,
    month: i32,
) -> Result<i64, DbError> {
    if let Some(existing_id) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 AND cash_transaction_type = 'Investment' \
           AND user_bank_account_id = $3 AND investment_type_id = $4 \
           AND year = $5 AND month = $6 \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(user_bank_account_id)
    .bind(investment_type_id)
    .bind(year)
    .bind(month)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(existing_id);
    }

    let (type_name,): (String,) = sqlx::query_as(
        "SELECT investment_type_name_fallback FROM investment_types WHERE id = $1",
    )
    .bind(investment_type_id)
    .fetch_one(&mut **tx)
    .await?;
    let (bank_name,): (String,) = sqlx::query_as(
        "SELECT user_bank_account_name FROM user_bank_accounts WHERE id = $1",
    )
    .bind(user_bank_account_id)
    .fetch_one(&mut **tx)
    .await?;

    let desc = rollup_description(&type_name, &bank_name, year, month);
    let month_u32 = u32::try_from(month.clamp(1, 12)).unwrap_or(1);
    let first_of_month =
        NaiveDate::from_ymd_opt(year, month_u32, 1).expect("valid investment rollup month");
    let dt = first_of_month.and_hms_opt(12, 0, 0).expect("valid noon");

    let cash_tx_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
            (user_id, context_id, description, date, month, year, starting_price, price, \
             paid, imported, cash_transaction_type, cash_installments_count, \
             user_bank_account_id, investment_type_id, created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, $5, $6, 0, 0, true, false, 'Investment', 1, $7, $8, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(desc)
    .bind(dt)
    .bind(month)
    .bind(year)
    .bind(user_bank_account_id)
    .bind(investment_type_id)
    .fetch_one(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO installments \
            (installment_type, cash_transaction_id, number, date, month, year, \
             starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES \
            ('CashInstallment', $1, 1, $2, $3, $4, 0, 0, true, 1, NOW(), NOW())",
    )
    .bind(cash_tx_id)
    .bind(dt)
    .bind(month)
    .bind(year)
    .execute(&mut **tx)
    .await?;

    if let Some(inv_cat_id) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM categories \
         WHERE user_id = $1 AND category_name = 'INVESTMENT' AND built_in = true \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    {
        sqlx::query(
            "INSERT INTO category_transactions \
                (transactable_type, transactable_id, category_id, created_at, updated_at) \
             VALUES ('CashTransaction', $1, $2, NOW(), NOW())",
        )
        .bind(cash_tx_id)
        .bind(inv_cat_id)
        .execute(&mut **tx)
        .await?;
    }

    let entity_id = if let Some(eid) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM entities \
         WHERE user_id = $1 AND entity_name = $2 \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(user_id)
    .bind(&bank_name)
    .fetch_optional(&mut **tx)
    .await?
    {
        eid
    } else {
        sqlx::query_scalar(
            "INSERT INTO entities (user_id, entity_name, built_in, created_at, updated_at) \
             VALUES ($1, $2, false, NOW(), NOW()) RETURNING id",
        )
        .bind(user_id)
        .bind(&bank_name)
        .fetch_one(&mut **tx)
        .await?
    };

    sqlx::query(
        "INSERT INTO entity_transactions \
            (transactable_type, transactable_id, entity_id, is_payer, price, price_to_be_returned, created_at, updated_at) \
         VALUES ('CashTransaction', $1, $2, false, 0, 0, NOW(), NOW())",
    )
    .bind(cash_tx_id)
    .bind(entity_id)
    .execute(&mut **tx)
    .await?;

    Ok(cash_tx_id)
}

async fn refresh_or_destroy_investment_rollup_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_tx_id: i64,
) -> Result<(), DbError> {
    let (count, sum_price, days): (i64, Option<i64>, Option<Vec<i32>>) = sqlx::query_as(
        "SELECT COUNT(*), SUM(price)::bigint, \
                ARRAY_AGG(EXTRACT(DAY FROM date)::int ORDER BY date ASC, id ASC) \
         FROM investments \
         WHERE cash_transaction_id = $1 AND piggy_bank_return_cash_transaction_id IS NULL",
    )
    .bind(cash_tx_id)
    .fetch_one(&mut **tx)
    .await?;

    if count == 0 {
        let meta: Option<(i64, Option<i64>)> = sqlx::query_as(
            "SELECT user_id, user_bank_account_id FROM cash_transactions WHERE id = $1 LIMIT 1",
        )
        .bind(cash_tx_id)
        .fetch_optional(&mut **tx)
        .await?;
        let (cats, ents) = collect_tx_allocation_ids_tx(tx, "CashTransaction", cash_tx_id).await?;
        sqlx::query(
            "DELETE FROM category_transactions \
             WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
        )
        .bind(cash_tx_id)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "DELETE FROM entity_transactions \
             WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
        )
        .bind(cash_tx_id)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "DELETE FROM installments \
             WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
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
        return Ok(());
    }

    let total_i32 = i32::try_from(sum_price.unwrap_or(0)).unwrap_or(i32::MAX);
    let day_list = days
        .unwrap_or_default()
        .into_iter()
        .map(|d| d.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let comment = format!("Days: [{day_list}]");

    sqlx::query(
        "UPDATE cash_transactions \
         SET price = $1, starting_price = $1, comment = $2, updated_at = NOW() \
         WHERE id = $3",
    )
    .bind(total_i32)
    .bind(comment)
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "UPDATE installments \
         SET price = $1, starting_price = $1, updated_at = NOW() \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $2",
    )
    .bind(total_i32)
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;

    if let Some(uid) = sqlx::query_scalar::<_, i64>(
        "SELECT user_id FROM cash_transactions WHERE id = $1 LIMIT 1",
    )
    .bind(cash_tx_id)
    .fetch_optional(&mut **tx)
    .await?
    {
        sync_cash_tx_rollups_tx(tx, uid, cash_tx_id, &[], &[], &[]).await?;
    }

    Ok(())
}

async fn snapshot_investment_with_rollup_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    investment_id: i64,
    rollup_cash_tx_id: Option<i64>,
) -> Result<Vec<GraphSnapshotItem>, DbError> {
    let mut items = Vec::new();
    if let Some(inv) = snapshot_row_tx(tx, "Investment", investment_id).await? {
        items.push(inv);
    }
    if let Some(cid) = rollup_cash_tx_id {
        items.extend(snapshot_cash_tx_graph_tx(tx, cid).await?);
    }
    Ok(items)
}

pub async fn create_investment(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: CreateInvestmentInput,
) -> Result<Result<InvestmentIndexRow, InvestmentError>, DbError> {
    let Ok(price_i32) = cents_to_pg(input.price) else {
        return Ok(Err(InvestmentError::InvalidPrice));
    };
    if price_i32 <= 0 {
        return Ok(Err(InvestmentError::InvalidPrice));
    }
    if let Some(err) = validate_investment_refs(
        pool,
        user_id,
        input.user_bank_account_id,
        input.investment_type_id,
    )
    .await?
    {
        return Ok(Err(err));
    }

    let dt = input.date.and_hms_opt(12, 0, 0).expect("valid noon");
    let month = i32::try_from(input.date.month()).unwrap_or(1);
    let year = input.date.year();

    let mut tx = pool.begin().await?;
    let existing_rollup_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 AND cash_transaction_type = 'Investment' \
           AND user_bank_account_id = $3 AND investment_type_id = $4 \
           AND year = $5 AND month = $6 \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(input.user_bank_account_id)
    .bind(input.investment_type_id)
    .bind(year)
    .bind(month)
    .fetch_optional(&mut *tx)
    .await?;
    let before_snap = match existing_rollup_id {
        Some(cid) => snapshot_cash_tx_graph_tx(&mut tx, cid).await?,
        None => Vec::new(),
    };
    let rollup_cash_tx_id = find_or_create_investment_rollup_tx(
        &mut tx,
        user_id,
        context_id,
        input.user_bank_account_id,
        input.investment_type_id,
        year,
        month,
    )
    .await?;

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO investments \
         (description, date, month, year, price, user_id, user_bank_account_id, \
          investment_type_id, context_id, cash_transaction_id, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(input.description.trim())
    .bind(dt)
    .bind(month)
    .bind(year)
    .bind(price_i32)
    .bind(user_id)
    .bind(input.user_bank_account_id)
    .bind(input.investment_type_id)
    .bind(context_id)
    .bind(rollup_cash_tx_id)
    .fetch_one(&mut *tx)
    .await?;

    refresh_or_destroy_investment_rollup_tx(&mut tx, rollup_cash_tx_id).await?;
    recalculate_context_balances_tx(&mut tx, context_id).await?;

    let after_snap = snapshot_investment_with_rollup_tx(&mut tx, id, Some(rollup_cash_tx_id)).await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "create_investment",
        &before_snap,
        &after_snap,
    )
    .await?;
    tx.commit().await?;

    let row = find_investment(pool, user_id, context_id, id)
        .await?
        .expect("just inserted");
    Ok(Ok(row))
}

#[allow(clippy::too_many_lines)]
pub async fn update_investment(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    id: i64,
    input: UpdateInvestmentInput,
) -> Result<Option<Result<InvestmentIndexRow, InvestmentError>>, DbError> {
    let Some(existing) = find_investment(pool, user_id, context_id, id).await? else {
        return Ok(None);
    };

    let next_bank = input
        .user_bank_account_id
        .unwrap_or(existing.user_bank_account_id);
    let next_type = input
        .investment_type_id
        .unwrap_or(existing.investment_type_id);
    if let Some(err) = validate_investment_refs(pool, user_id, next_bank, next_type).await? {
        return Ok(Some(Err(err)));
    }

    let is_pb_valuation = existing.piggy_bank_return_cash_transaction_id.is_some();
    let next_price = match input.price {
        Some(p) => match cents_to_pg(p) {
            Ok(v) if is_pb_valuation && v != 0 => v,
            Ok(v) if !is_pb_valuation && v > 0 => v,
            _ => return Ok(Some(Err(InvestmentError::InvalidPrice))),
        },
        None => existing.price,
    };
    let next_date = input
        .date
        .map_or(existing.date, |d| d.and_hms_opt(12, 0, 0).expect("valid noon"));
    let next_month = i32::try_from(next_date.month()).unwrap_or(1);
    let next_year = next_date.year();
    let next_desc = input
        .description
        .map(|s| s.trim().to_owned())
        .or_else(|| existing.description.clone());

    let mut tx = pool.begin().await?;
    let mut before_snap = snapshot_investment_with_rollup_tx(
        &mut tx,
        id,
        if is_pb_valuation {
            None
        } else {
            existing.cash_transaction_id
        },
    )
    .await?;

    let next_cash_tx_id = if is_pb_valuation {
        existing.cash_transaction_id
    } else {
        let existing_target_id: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM cash_transactions \
             WHERE user_id = $1 AND context_id = $2 AND cash_transaction_type = 'Investment' \
               AND user_bank_account_id = $3 AND investment_type_id = $4 \
               AND year = $5 AND month = $6 \
             ORDER BY id ASC LIMIT 1",
        )
        .bind(user_id)
        .bind(context_id)
        .bind(next_bank)
        .bind(next_type)
        .bind(next_year)
        .bind(next_month)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(tid) = existing_target_id
            && Some(tid) != existing.cash_transaction_id
        {
            before_snap.extend(snapshot_cash_tx_graph_tx(&mut tx, tid).await?);
        }
        Some(
            find_or_create_investment_rollup_tx(
                &mut tx,
                user_id,
                context_id,
                next_bank,
                next_type,
                next_year,
                next_month,
            )
            .await?,
        )
    };

    sqlx::query(
        "UPDATE investments \
         SET description = $1, date = $2, month = $3, year = $4, price = $5, \
             user_bank_account_id = $6, investment_type_id = $7, cash_transaction_id = $8, updated_at = NOW() \
         WHERE id = $9 AND user_id = $10 AND context_id = $11",
    )
    .bind(next_desc.clone())
    .bind(next_date)
    .bind(next_month)
    .bind(next_year)
    .bind(next_price)
    .bind(next_bank)
    .bind(next_type)
    .bind(next_cash_tx_id)
    .bind(id)
    .bind(user_id)
    .bind(context_id)
    .execute(&mut *tx)
    .await?;

    if !is_pb_valuation {
        if let Some(old_id) = existing.cash_transaction_id
            && Some(old_id) != next_cash_tx_id
        {
            refresh_or_destroy_investment_rollup_tx(&mut tx, old_id).await?;
        }
        if let Some(new_id) = next_cash_tx_id {
            refresh_or_destroy_investment_rollup_tx(&mut tx, new_id).await?;
        }
        recalculate_context_balances_tx(&mut tx, context_id).await?;
    }

    let mut after_snap = snapshot_investment_with_rollup_tx(
        &mut tx,
        id,
        if is_pb_valuation {
            None
        } else {
            next_cash_tx_id
        },
    )
    .await?;
    if !is_pb_valuation
        && let Some(old_id) = existing.cash_transaction_id
        && Some(old_id) != next_cash_tx_id
    {
        after_snap.extend(snapshot_cash_tx_graph_tx(&mut tx, old_id).await?);
    }
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "update_investment",
        &before_snap,
        &after_snap,
    )
    .await?;
    tx.commit().await?;

    let updated = find_investment(pool, user_id, context_id, id)
        .await?
        .expect("still exists");
    Ok(Some(Ok(updated)))
}

pub async fn delete_investment(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    id: i64,
) -> Result<bool, DbError> {
    let mut tx = pool.begin().await?;
    let existing_meta: Option<(Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT cash_transaction_id, piggy_bank_return_cash_transaction_id \
         FROM investments WHERE id = $1 AND user_id = $2 AND context_id = $3",
    )
    .bind(id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(&mut *tx)
    .await?;
    let rollup_opt = match existing_meta {
        Some((cid, None)) => cid,
        _ => None,
    };
    let before_snap = snapshot_investment_with_rollup_tx(&mut tx, id, rollup_opt).await?;
    let result =
        sqlx::query("DELETE FROM investments WHERE id = $1 AND user_id = $2 AND context_id = $3")
            .bind(id)
            .bind(user_id)
            .bind(context_id)
            .execute(&mut *tx)
            .await?;
    if result.rows_affected() > 0 {
        let after_snap = if let Some(rollup_id) = rollup_opt {
            refresh_or_destroy_investment_rollup_tx(&mut tx, rollup_id).await?;
            recalculate_context_balances_tx(&mut tx, context_id).await?;
            snapshot_cash_tx_graph_tx(&mut tx, rollup_id).await?
        } else {
            Vec::new()
        };
        record_graph_diff_audit_tx(
            &mut tx,
            user_id,
            Some(context_id),
            "delete_investment",
            &before_snap,
            &after_snap,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(result.rows_affected() > 0)
}
