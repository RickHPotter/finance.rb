use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate, NaiveDateTime};
use finance_domain::{APP_TIMEZONE, AuditEventKind, Cents, TextColourMode, assess_contrast};
use serde_json::json;
use sqlx::{FromRow, PgPool};
use thiserror::Error;

use crate::pool::DbError;
use crate::repos::audits::{SimpleAuditEntry, record_simple_audit_tx};
use crate::repos::card_transactions::MonthYearCount;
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

pub async fn create_investment(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: CreateInvestmentInput,
) -> Result<Result<InvestmentIndexRow, InvestmentError>, DbError> {
    let Ok(price_i32) = cents_to_pg(input.price) else {
        return Ok(Err(InvestmentError::InvalidPrice));
    };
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
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO investments \
         (description, date, month, year, price, user_id, user_bank_account_id, \
          investment_type_id, context_id, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW(), NOW()) \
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
    .fetch_one(&mut *tx)
    .await?;

    record_simple_audit_tx(
        &mut tx,
        SimpleAuditEntry {
            user_id,
            context_id: Some(context_id),
            action: "create_investment",
            item_type: "Investment",
            item_id: id,
            event: AuditEventKind::Create,
            object: Some(json!({
                "id": id,
                "description": input.description.trim(),
                "price": price_i32,
            })),
            object_changes: Some(json!({
                "description": [null, input.description.trim()],
                "price": [null, price_i32],
            })),
        },
    )
    .await?;
    tx.commit().await?;

    let row = find_investment(pool, user_id, context_id, id)
        .await?
        .expect("just inserted");
    Ok(Ok(row))
}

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

    let next_price = match input.price {
        Some(p) => match cents_to_pg(p) {
            Ok(v) => v,
            Err(_) => return Ok(Some(Err(InvestmentError::InvalidPrice))),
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
    sqlx::query(
        "UPDATE investments \
         SET description = $1, date = $2, month = $3, year = $4, price = $5, \
             user_bank_account_id = $6, investment_type_id = $7, updated_at = NOW() \
         WHERE id = $8 AND user_id = $9 AND context_id = $10",
    )
    .bind(next_desc.clone())
    .bind(next_date)
    .bind(next_month)
    .bind(next_year)
    .bind(next_price)
    .bind(next_bank)
    .bind(next_type)
    .bind(id)
    .bind(user_id)
    .bind(context_id)
    .execute(&mut *tx)
    .await?;

    record_simple_audit_tx(
        &mut tx,
        SimpleAuditEntry {
            user_id,
            context_id: Some(context_id),
            action: "update_investment",
            item_type: "Investment",
            item_id: id,
            event: AuditEventKind::Update,
            object: Some(json!({
                "id": id,
                "description": existing.description,
                "price": existing.price,
            })),
            object_changes: Some(json!({
                "description": [existing.description, next_desc],
                "price": [existing.price, next_price],
            })),
        },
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
    let result =
        sqlx::query("DELETE FROM investments WHERE id = $1 AND user_id = $2 AND context_id = $3")
            .bind(id)
            .bind(user_id)
            .bind(context_id)
            .execute(&mut *tx)
            .await?;
    if result.rows_affected() > 0 {
        record_simple_audit_tx(
            &mut tx,
            SimpleAuditEntry {
                user_id,
                context_id: Some(context_id),
                action: "delete_investment",
                item_type: "Investment",
                item_id: id,
                event: AuditEventKind::Destroy,
                object: Some(json!({ "id": id })),
                object_changes: None,
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(result.rows_affected() > 0)
}
