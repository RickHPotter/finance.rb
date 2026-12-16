use chrono::{Datelike, NaiveDate, NaiveDateTime};
use finance_domain::{
    APP_TIMEZONE, Cents, InstallmentSnapshot, add_months_clamped, can_destroy_with_history,
    can_edit_unpaid_future_installments, has_paid_history, split_installments,
};
use sqlx::{FromRow, PgPool};

use crate::pool::DbError;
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
pub struct CreateCashTransactionInput {
    pub description: String,
    pub comment: Option<String>,
    pub date: NaiveDate,
    pub price: Cents,
    pub installments_count: u32,
    pub paid: Option<bool>,
    pub user_bank_account_id: Option<i64>,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateCashTransactionInput {
    pub description: Option<String>,
    pub comment: Option<Option<String>>,
    pub date: Option<NaiveDate>,
    pub price: Option<Cents>,
    pub user_bank_account_id: Option<Option<i64>>,
    pub historical_correction_confirmation: bool,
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
                cash_installments_count, user_card_id, user_bank_account_id \
         FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 \
           AND ($3::integer IS NULL OR year = $3) \
           AND ($4::integer IS NULL OR month = $4) \
           AND ($5::boolean IS NULL OR paid = $5) \
           AND ($6::text IS NULL OR description ILIKE $6) \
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
                cash_installments_count, user_card_id, user_bank_account_id \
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

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    let all_paid = plan
        .iter()
        .all(|item| default_paid_for_date(item.date, input.paid, today));
    let count_i32 = i32::try_from(input.installments_count).unwrap_or(1);
    let tx_ts = input
        .date
        .and_hms_opt(12, 0, 0)
        .unwrap_or_else(|| input.date.and_hms_opt(0, 0, 0).unwrap_or_default());

    let mut tx = pool.begin().await?;

    let parent = sqlx::query_as::<_, CashTransactionRecord>(
        "INSERT INTO cash_transactions \
            (user_id, context_id, description, comment, date, month, year, starting_price, price, \
             paid, imported, cash_installments_count, user_bank_account_id, created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9, false, $10, $11, NOW(), NOW()) \
         RETURNING id, user_id, context_id, description, comment, date, month, year, \
                   starting_price, price, paid, imported, cash_transaction_type, \
                   cash_installments_count, user_card_id, user_bank_account_id",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(description)
    .bind(input.comment)
    .bind(tx_ts)
    .bind(i32::try_from(input.date.month()).unwrap_or(1))
    .bind(input.date.year())
    .bind(price_i32)
    .bind(all_paid)
    .bind(count_i32)
    .bind(input.user_bank_account_id)
    .fetch_one(&mut *tx)
    .await?;

    insert_cash_installments_tx(&mut tx, parent.id, &plan, input.paid, today, count_i32).await?;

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

async fn insert_cash_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    parent_id: i64,
    plan: &[finance_domain::InstallmentPlanItem],
    explicit_paid: Option<bool>,
    today: NaiveDate,
    count_i32: i32,
) -> Result<(), DbError> {
    for item in plan {
        let inst_paid = default_paid_for_date(item.date, explicit_paid, today);
        let inst_price = cents_to_pg(item.price).map_err(|_| DbError::InvalidPoolSetting {
            detail: "installment price overflow",
        })?;
        let inst_ts = item
            .date
            .and_hms_opt(12, 0, 0)
            .unwrap_or_else(|| item.date.and_hms_opt(0, 0, 0).unwrap_or_default());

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
        .bind(i32::try_from(item.date.month()).unwrap_or(1))
        .bind(item.date.year())
        .bind(inst_price)
        .bind(inst_paid)
        .bind(count_i32)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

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

    let next_comment = input.comment.unwrap_or(existing.comment);
    let next_bank = input
        .user_bank_account_id
        .unwrap_or(existing.user_bank_account_id);
    let next_date_ts = input
        .date
        .and_then(|d| d.and_hms_opt(12, 0, 0))
        .unwrap_or(existing.date);
    let next_month = input
        .date
        .and_then(|d| i32::try_from(d.month()).ok())
        .unwrap_or(existing.month);
    let next_year = input.date.map_or(existing.year, |d| d.year());

    let mut tx = pool.begin().await?;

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

    apply_propagated_dates_tx(&mut tx, propagated).await?;

    sqlx::query(
        "UPDATE cash_transactions \
         SET description = $1, comment = $2, date = $3, month = $4, year = $5, \
             user_bank_account_id = $6, updated_at = NOW() \
         WHERE id = $7",
    )
    .bind(next_description)
    .bind(next_comment)
    .bind(next_date_ts)
    .bind(next_month)
    .bind(next_year)
    .bind(next_bank)
    .bind(existing.id)
    .execute(&mut *tx)
    .await?;

    recalculate_context_balances_tx(&mut tx, context_id).await?;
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

    if paid_history && !input.historical_correction_confirmation && let Some(price) = input.price {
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

    if paid_history && !input.historical_correction_confirmation && !propagated.is_empty() {
        let proposed_dates: Vec<NaiveDate> = propagated.iter().map(|(_, d)| *d).collect();
        if !can_edit_unpaid_future_installments(snapshots, &proposed_dates) {
            return Ok(Err(CashTxError::PaidHistoryDateInvalid));
        }
    }

    Ok(Ok((next_description, propagated)))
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

async fn apply_propagated_dates_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    propagated: Vec<(i64, NaiveDate)>,
) -> Result<(), DbError> {
    for (inst_id, new_inst_date) in propagated {
        let inst_ts = new_inst_date
            .and_hms_opt(12, 0, 0)
            .unwrap_or_else(|| new_inst_date.and_hms_opt(0, 0, 0).unwrap_or_default());
        sqlx::query(
            "UPDATE installments SET date = $1, month = $2, year = $3, updated_at = NOW() WHERE id = $4",
        )
        .bind(inst_ts)
        .bind(i32::try_from(new_inst_date.month()).unwrap_or(1))
        .bind(new_inst_date.year())
        .bind(inst_id)
        .execute(&mut **tx)
        .await?;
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

    tx.commit().await?;

    find_cash_transaction_with_installments(pool, user_id, context_id, cash_transaction_id).await
}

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

    recalculate_context_balances_tx(&mut tx, context_id).await?;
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
