use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate};
use finance_domain::{
    APP_TIMEZONE, CardKind, Cents, brasilia_naive_to_utc_naive, calculate_reference_dates,
};
use sqlx::{FromRow, PgPool};

use crate::pool::DbError;
use crate::repos::audits::{
    record_graph_diff_audit_tx, snapshot_cash_tx_graph_tx, snapshot_row_tx,
    snapshot_user_card_graph_tx,
};
use crate::repos::cash_transactions::recalculate_context_balances_tx;
use crate::types::cents_to_pg;

#[derive(Debug, Clone, FromRow)]
pub struct BankRecord {
    pub id: i64,
    pub bank_name: String,
    pub bank_code: i32,
}

#[derive(Debug, Clone, FromRow)]
pub struct CardRecord {
    pub id: i64,
    pub card_name: String,
    pub bank_id: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserBankAccountRecord {
    pub id: i64,
    pub user_id: i64,
    pub bank_id: i64,
    pub user_bank_account_name: Option<String>,
    pub agency_number: Option<i32>,
    pub account_number: Option<i32>,
    pub active: bool,
    pub balance: i32,
    pub cash_transactions_count: i32,
    pub cash_transactions_total: i32,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserBankAccountDetailRecord {
    pub id: i64,
    pub user_id: i64,
    pub bank_id: i64,
    pub bank_name: String,
    pub user_bank_account_name: Option<String>,
    pub agency_number: Option<i32>,
    pub account_number: Option<i32>,
    pub active: bool,
    pub balance: i32,
    pub cash_transactions_count: i32,
    pub cash_transactions_total: i32,
    pub income_total: i64,
    pub outcome_total: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserCardRecord {
    pub id: i64,
    pub user_id: i64,
    pub card_id: i64,
    pub user_card_name: String,
    pub card_kind: String,
    pub due_date_day: Option<i32>,
    pub days_until_due_date: Option<i32>,
    pub min_spend: Option<i32>,
    pub credit_limit: Option<i32>,
    pub user_bank_account_id: Option<i64>,
    pub active: bool,
    pub card_transactions_count: i32,
    pub card_transactions_total: i32,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserCardDetailRecord {
    pub id: i64,
    pub user_id: i64,
    pub card_id: i64,
    pub card_brand_name: String,
    pub user_card_name: String,
    pub card_kind: String,
    pub due_date_day: Option<i32>,
    pub days_until_due_date: Option<i32>,
    pub min_spend: Option<i32>,
    pub credit_limit: Option<i32>,
    pub user_bank_account_id: Option<i64>,
    pub active: bool,
    pub card_transactions_count: i32,
    pub card_transactions_total: i32,
}

#[derive(Debug, Clone, FromRow)]
pub struct ReferenceRecord {
    pub id: i64,
    pub user_card_id: i64,
    pub context_id: i64,
    pub month: i32,
    pub year: i32,
    pub reference_closing_date: NaiveDate,
    pub reference_date: NaiveDate,
}

#[derive(Debug, Clone, FromRow)]
pub struct ReferenceListItemRecord {
    pub id: i64,
    pub user_card_id: i64,
    pub context_id: i64,
    pub month: i32,
    pub year: i32,
    pub reference_closing_date: NaiveDate,
    pub reference_date: NaiveDate,
    pub has_unpaid_invoice: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardOrBankError {
    BankNotFound,
    CardNotFound,
    InvalidBankAccountName,
    InvalidCardKind,
    InvalidCardName,
    DuplicateCardName,
    CreditFieldsRequired,
    InvalidDueDateDay,
    InvalidDaysUntilDueDate,
    InvalidCreditAmount,
    DebitBankAccountRequired,
    BankAccountNotOwned,
    BankAccountForbiddenForCardKind,
    CardKindLockedByUsage,
    NotCreditCard,
    BankAccountInUse,
    CardInUse,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateBankAccountInput {
    pub bank_id: Option<i64>,
    pub name: Option<String>,
    pub agency_number: Option<Option<i32>>,
    pub account_number: Option<Option<i32>>,
    pub active: Option<bool>,
    pub balance: Option<Cents>,
}

#[derive(Debug, Clone)]
pub struct CreateBankAccountInput {
    pub bank_id: i64,
    pub name: String,
    pub agency_number: Option<i32>,
    pub account_number: Option<i32>,
    pub initial_balance: Cents,
}

#[derive(Debug, Clone)]
pub struct CreateUserCardInput {
    pub card_id: i64,
    pub name: Option<String>,
    pub card_kind: CardKind,
    pub due_date_day: Option<i32>,
    pub days_until_due_date: Option<i32>,
    pub min_spend: Option<Cents>,
    pub credit_limit: Option<Cents>,
    pub user_bank_account_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct UpdateUserCardInput {
    pub name: Option<String>,
    pub card_kind: Option<CardKind>,
    pub due_date_day: Option<i32>,
    pub days_until_due_date: Option<i32>,
    pub min_spend: Option<Cents>,
    pub credit_limit: Option<Cents>,
    pub user_bank_account_id: Option<Option<i64>>,
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Copy)]
struct ValidatedCardFields {
    due_date_day: Option<i32>,
    days_until_due_date: Option<i32>,
    min_spend: Option<i32>,
    credit_limit: Option<i32>,
    user_bank_account_id: Option<i64>,
}

#[must_use]
pub fn validate_non_empty_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 255 {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn validate_card_kind_fields(
    card_kind: CardKind,
    due_date_day: Option<i32>,
    days_until_due_date: Option<i32>,
    min_spend: Option<Cents>,
    credit_limit: Option<Cents>,
    user_bank_account_id: Option<i64>,
) -> Result<ValidatedCardFields, CardOrBankError> {
    match card_kind {
        CardKind::Credit => {
            if user_bank_account_id.is_some() {
                return Err(CardOrBankError::BankAccountForbiddenForCardKind);
            }
            let (Some(day), Some(days), Some(min_sp), Some(limit)) =
                (due_date_day, days_until_due_date, min_spend, credit_limit)
            else {
                return Err(CardOrBankError::CreditFieldsRequired);
            };
            if !(1..=31).contains(&day) {
                return Err(CardOrBankError::InvalidDueDateDay);
            }
            if days < 0 {
                return Err(CardOrBankError::InvalidDaysUntilDueDate);
            }
            let min_i32 =
                cents_to_pg(min_sp).map_err(|_| CardOrBankError::InvalidCreditAmount)?;
            let limit_i32 =
                cents_to_pg(limit).map_err(|_| CardOrBankError::InvalidCreditAmount)?;

            Ok(ValidatedCardFields {
                due_date_day: Some(day),
                days_until_due_date: Some(days),
                min_spend: Some(min_i32),
                credit_limit: Some(limit_i32),
                user_bank_account_id: None,
            })
        }
        CardKind::Debit => {
            let Some(bank_acc_id) = user_bank_account_id else {
                return Err(CardOrBankError::DebitBankAccountRequired);
            };
            Ok(ValidatedCardFields {
                due_date_day: None,
                days_until_due_date: None,
                min_spend: None,
                credit_limit: None,
                user_bank_account_id: Some(bank_acc_id),
            })
        }
        CardKind::Prepaid => {
            if user_bank_account_id.is_some() {
                return Err(CardOrBankError::BankAccountForbiddenForCardKind);
            }
            Ok(ValidatedCardFields {
                due_date_day: None,
                days_until_due_date: None,
                min_spend: None,
                credit_limit: None,
                user_bank_account_id: None,
            })
        }
    }
}

pub async fn list_banks(pool: &PgPool) -> Result<Vec<BankRecord>, DbError> {
    let rows = sqlx::query_as::<_, BankRecord>(
        "SELECT id, bank_name, bank_code FROM banks ORDER BY bank_name ASC, id ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_cards(pool: &PgPool) -> Result<Vec<CardRecord>, DbError> {
    let rows = sqlx::query_as::<_, CardRecord>(
        "SELECT id, card_name, bank_id FROM cards ORDER BY card_name ASC, id ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

const BANK_ACCOUNT_DETAIL_SELECT: &str = "\
    SELECT uba.id, uba.user_id, uba.bank_id, b.bank_name, uba.user_bank_account_name, \
           uba.agency_number, uba.account_number, uba.active, uba.balance, \
           uba.cash_transactions_count, uba.cash_transactions_total, \
           COALESCE((SELECT SUM(ct.price)::bigint FROM cash_transactions ct WHERE ct.user_bank_account_id = uba.id AND ct.price > 0), 0) AS income_total, \
           COALESCE((SELECT SUM(ct.price)::bigint FROM cash_transactions ct WHERE ct.user_bank_account_id = uba.id AND ct.price < 0), 0) AS outcome_total \
    FROM user_bank_accounts uba \
    INNER JOIN banks b ON b.id = uba.bank_id";

const USER_CARD_DETAIL_SELECT: &str = "\
    SELECT uc.id, uc.user_id, uc.card_id, c.card_name AS card_brand_name, uc.user_card_name, \
           uc.card_kind, uc.due_date_day, uc.days_until_due_date, uc.min_spend, \
           uc.credit_limit, uc.user_bank_account_id, uc.active, \
           uc.card_transactions_count, uc.card_transactions_total \
    FROM user_cards uc \
    INNER JOIN cards c ON c.id = uc.card_id";

pub async fn list_user_bank_accounts(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<UserBankAccountRecord>, DbError> {
    let rows = sqlx::query_as::<_, UserBankAccountRecord>(
        "SELECT id, user_id, bank_id, user_bank_account_name, agency_number, account_number, \
                active, balance, cash_transactions_count, cash_transactions_total \
         FROM user_bank_accounts \
         WHERE user_id = $1 \
         ORDER BY active DESC, id ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_user_bank_accounts_detailed(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<UserBankAccountDetailRecord>, DbError> {
    let sql = format!("{BANK_ACCOUNT_DETAIL_SELECT} WHERE uba.user_id = $1 ORDER BY uba.active DESC, uba.id ASC");
    sqlx::query_as::<_, UserBankAccountDetailRecord>(&sql)
        .bind(user_id)
        .fetch_all(pool)
        .await
        .map_err(DbError::Sqlx)
}

pub async fn find_owned_user_bank_account_detailed(
    pool: &PgPool,
    user_id: i64,
    account_id: i64,
) -> Result<Option<UserBankAccountDetailRecord>, DbError> {
    let sql = format!("{BANK_ACCOUNT_DETAIL_SELECT} WHERE uba.id = $1 AND uba.user_id = $2 LIMIT 1");
    sqlx::query_as::<_, UserBankAccountDetailRecord>(&sql)
        .bind(account_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .map_err(DbError::Sqlx)
}

pub async fn update_user_bank_account(
    pool: &PgPool,
    user_id: i64,
    account_id: i64,
    input: UpdateBankAccountInput,
) -> Result<Option<Result<UserBankAccountDetailRecord, CardOrBankError>>, DbError> {
    let Some(existing) = find_owned_user_bank_account_detailed(pool, user_id, account_id).await? else {
        return Ok(None);
    };

    let next_bank_id = input.bank_id.unwrap_or(existing.bank_id);
    if input.bank_id.is_some() {
        let bank_exists: Option<i64> = sqlx::query_scalar("SELECT id FROM banks WHERE id = $1 LIMIT 1")
            .bind(next_bank_id)
            .fetch_optional(pool)
            .await?;
        if bank_exists.is_none() {
            return Ok(Some(Err(CardOrBankError::BankNotFound)));
        }
    }

    let next_name = match input.name {
        Some(raw) => match validate_non_empty_name(&raw) {
            Some(valid) => Some(valid),
            None => return Ok(Some(Err(CardOrBankError::InvalidBankAccountName))),
        },
        None => existing.user_bank_account_name.clone(),
    };

    let next_agency = input.agency_number.unwrap_or(existing.agency_number);
    let next_account = input.account_number.unwrap_or(existing.account_number);
    let next_active = input.active.unwrap_or(existing.active);
    let next_balance = match input.balance {
        Some(b) => match cents_to_pg(b) {
            Ok(v) => v,
            Err(_) => return Ok(Some(Err(CardOrBankError::InvalidCreditAmount))),
        },
        None => existing.balance,
    };

    let mut tx = pool.begin().await?;
    let before_snap = snapshot_row_tx(&mut tx, "UserBankAccount", account_id)
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    sqlx::query(
        "UPDATE user_bank_accounts \
         SET bank_id = $1, user_bank_account_name = $2, agency_number = $3, account_number = $4, \
             active = $5, balance = $6, updated_at = NOW() \
         WHERE id = $7 AND user_id = $8",
    )
    .bind(next_bank_id)
    .bind(next_name.clone())
    .bind(next_agency)
    .bind(next_account)
    .bind(next_active)
    .bind(next_balance)
    .bind(account_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    let after_snap = snapshot_row_tx(&mut tx, "UserBankAccount", account_id)
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        None,
        "update_user_bank_account",
        &before_snap,
        &after_snap,
    )
    .await?;
    tx.commit().await?;

    Ok(find_owned_user_bank_account_detailed(pool, user_id, account_id)
        .await?
        .map(Ok))
}

pub async fn delete_user_bank_account(
    pool: &PgPool,
    user_id: i64,
    account_id: i64,
) -> Result<Option<Result<(), CardOrBankError>>, DbError> {
    if !bank_account_owned_by_user(pool, user_id, account_id).await? {
        return Ok(None);
    }

    let in_use: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM cash_transactions WHERE user_bank_account_id = $1) \
             OR EXISTS(SELECT 1 FROM user_cards WHERE user_bank_account_id = $1)",
    )
    .bind(account_id)
    .fetch_one(pool)
    .await?;

    if in_use {
        return Ok(Some(Err(CardOrBankError::BankAccountInUse)));
    }

    let mut tx = pool.begin().await?;
    let before_snap = snapshot_row_tx(&mut tx, "UserBankAccount", account_id)
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    sqlx::query("DELETE FROM user_bank_accounts WHERE id = $1 AND user_id = $2")
        .bind(account_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        None,
        "delete_user_bank_account",
        &before_snap,
        &[],
    )
    .await?;
    tx.commit().await?;

    Ok(Some(Ok(())))
}

pub async fn list_user_cards_detailed(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<UserCardDetailRecord>, DbError> {
    let sql = format!("{USER_CARD_DETAIL_SELECT} WHERE uc.user_id = $1 ORDER BY uc.active DESC, uc.id ASC");
    sqlx::query_as::<_, UserCardDetailRecord>(&sql)
        .bind(user_id)
        .fetch_all(pool)
        .await
        .map_err(DbError::Sqlx)
}

pub async fn find_owned_user_card_detailed(
    pool: &PgPool,
    user_id: i64,
    user_card_id: i64,
) -> Result<Option<UserCardDetailRecord>, DbError> {
    let sql = format!("{USER_CARD_DETAIL_SELECT} WHERE uc.id = $1 AND uc.user_id = $2 LIMIT 1");
    sqlx::query_as::<_, UserCardDetailRecord>(&sql)
        .bind(user_card_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .map_err(DbError::Sqlx)
}

pub async fn delete_user_card(
    pool: &PgPool,
    user_id: i64,
    user_card_id: i64,
) -> Result<Option<Result<(), CardOrBankError>>, DbError> {
    if find_owned_user_card(pool, user_id, user_card_id)
        .await?
        .is_none()
    {
        return Ok(None);
    }

    if user_card_has_transactions(pool, user_card_id).await? {
        return Ok(Some(Err(CardOrBankError::CardInUse)));
    }

    let mut tx = pool.begin().await?;
    let before_graph = snapshot_user_card_graph_tx(&mut tx, user_card_id).await?;
    sqlx::query(r#"DELETE FROM "references" WHERE user_card_id = $1"#)
        .bind(user_card_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM user_cards WHERE id = $1 AND user_id = $2")
        .bind(user_card_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        None,
        "delete_user_card",
        &before_graph,
        &[],
    )
    .await?;
    tx.commit().await?;

    Ok(Some(Ok(())))
}

pub async fn create_user_bank_account(
    pool: &PgPool,
    user_id: i64,
    input: CreateBankAccountInput,
) -> Result<Result<UserBankAccountRecord, CardOrBankError>, DbError> {
    let Some(name) = validate_non_empty_name(&input.name) else {
        return Ok(Err(CardOrBankError::InvalidBankAccountName));
    };

    let bank_exists: Option<i64> = sqlx::query_scalar("SELECT id FROM banks WHERE id = $1 LIMIT 1")
        .bind(input.bank_id)
        .fetch_optional(pool)
        .await?;
    if bank_exists.is_none() {
        return Ok(Err(CardOrBankError::BankNotFound));
    }

    let Ok(balance_i32) = cents_to_pg(input.initial_balance) else {
        return Ok(Err(CardOrBankError::InvalidCreditAmount));
    };

    let mut tx = pool.begin().await?;
    let created = sqlx::query_as::<_, UserBankAccountRecord>(
        "INSERT INTO user_bank_accounts \
            (user_id, bank_id, user_bank_account_name, agency_number, account_number, active, balance, created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, $5, true, $6, NOW(), NOW()) \
         RETURNING id, user_id, bank_id, user_bank_account_name, agency_number, account_number, \
                   active, balance, cash_transactions_count, cash_transactions_total",
    )
    .bind(user_id)
    .bind(input.bank_id)
    .bind(name.clone())
    .bind(input.agency_number)
    .bind(input.account_number)
    .bind(balance_i32)
    .fetch_one(&mut *tx)
    .await?;

    let after_snap = snapshot_row_tx(&mut tx, "UserBankAccount", created.id)
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        None,
        "create_user_bank_account",
        &[],
        &after_snap,
    )
    .await?;
    tx.commit().await?;

    Ok(Ok(created))
}

pub async fn set_user_bank_account_active(
    pool: &PgPool,
    user_id: i64,
    account_id: i64,
    active: bool,
) -> Result<Option<UserBankAccountRecord>, DbError> {
    let updated = sqlx::query_as::<_, UserBankAccountRecord>(
        "UPDATE user_bank_accounts \
         SET active = $1, updated_at = NOW() \
         WHERE id = $2 AND user_id = $3 \
         RETURNING id, user_id, bank_id, user_bank_account_name, agency_number, account_number, \
                   active, balance, cash_transactions_count, cash_transactions_total",
    )
    .bind(active)
    .bind(account_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(updated)
}

pub async fn list_user_cards(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<UserCardRecord>, DbError> {
    let rows = sqlx::query_as::<_, UserCardRecord>(
        "SELECT id, user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, \
                min_spend, credit_limit, user_bank_account_id, active, card_transactions_count, card_transactions_total \
         FROM user_cards \
         WHERE user_id = $1 \
         ORDER BY active DESC, id ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn find_owned_user_card(
    pool: &PgPool,
    user_id: i64,
    user_card_id: i64,
) -> Result<Option<UserCardRecord>, DbError> {
    let row = sqlx::query_as::<_, UserCardRecord>(
        "SELECT id, user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, \
                min_spend, credit_limit, user_bank_account_id, active, card_transactions_count, card_transactions_total \
         FROM user_cards \
         WHERE id = $1 AND user_id = $2 \
         LIMIT 1",
    )
    .bind(user_card_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn create_user_card(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: CreateUserCardInput,
) -> Result<Result<UserCardRecord, CardOrBankError>, DbError> {
    let card_name: Option<String> =
        sqlx::query_scalar("SELECT card_name FROM cards WHERE id = $1 LIMIT 1")
            .bind(input.card_id)
            .fetch_optional(pool)
            .await?;

    let Some(default_card_name) = card_name else {
        return Ok(Err(CardOrBankError::CardNotFound));
    };

    let final_name = match input.name {
        Some(raw) => match validate_non_empty_name(&raw) {
            Some(valid) => valid,
            None => return Ok(Err(CardOrBankError::InvalidCardName)),
        },
        None => default_card_name,
    };

    let validated = match validate_card_kind_fields(
        input.card_kind,
        input.due_date_day,
        input.days_until_due_date,
        input.min_spend,
        input.credit_limit,
        input.user_bank_account_id,
    ) {
        Ok(v) => v,
        Err(err) => return Ok(Err(err)),
    };

    if let Some(bank_acc_id) = validated.user_bank_account_id
        && !bank_account_owned_by_user(pool, user_id, bank_acc_id).await?
    {
        return Ok(Err(CardOrBankError::BankAccountNotOwned));
    }

    let mut tx = pool.begin().await?;
    let created = sqlx::query_as::<_, UserCardRecord>(
        "INSERT INTO user_cards \
            (user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, \
             min_spend, credit_limit, user_bank_account_id, active, created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, $5, $6, $7, $8, $9, true, NOW(), NOW()) \
         RETURNING id, user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, \
                   min_spend, credit_limit, user_bank_account_id, active, card_transactions_count, card_transactions_total",
    )
    .bind(user_id)
    .bind(input.card_id)
    .bind(final_name.clone())
    .bind(input.card_kind.as_str())
    .bind(validated.due_date_day)
    .bind(validated.days_until_due_date)
    .bind(validated.min_spend)
    .bind(validated.credit_limit)
    .bind(validated.user_bank_account_id)
    .fetch_one(&mut *tx)
    .await;

    match created {
        Ok(record) => {
            if input.card_kind == CardKind::Credit
                && let (Some(due_day_i32), Some(days_until_i32)) =
                    (record.due_date_day, record.days_until_due_date)
                && let Ok(due_day) = u32::try_from(due_day_i32)
            {
                let today_brt = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
                ensure_current_cycle_reference_tx(
                    &mut tx,
                    record.id,
                    context_id,
                    today_brt,
                    due_day,
                    i64::from(days_until_i32),
                )
                .await?;
            }
            let after_graph = snapshot_user_card_graph_tx(&mut tx, record.id).await?;
            record_graph_diff_audit_tx(
                &mut tx,
                user_id,
                None,
                "create_user_card",
                &[],
                &after_graph,
            )
            .await?;
            tx.commit().await?;
            Ok(Ok(record))
        }
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            Ok(Err(CardOrBankError::DuplicateCardName))
        }
        Err(err) => Err(DbError::Sqlx(err)),
    }
}

#[allow(clippy::too_many_lines)]
pub async fn update_user_card(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    user_card_id: i64,
    input: UpdateUserCardInput,
) -> Result<Option<Result<UserCardRecord, CardOrBankError>>, DbError> {
    let Some(existing) = find_owned_user_card(pool, user_id, user_card_id).await? else {
        return Ok(None);
    };

    let current_kind = CardKind::parse(&existing.card_kind).unwrap_or(CardKind::Credit);
    let next_kind = input.card_kind.unwrap_or(current_kind);

    if next_kind != current_kind && user_card_has_transactions(pool, user_card_id).await? {
        return Ok(Some(Err(CardOrBankError::CardKindLockedByUsage)));
    }

    let next_name = match input.name {
        Some(raw) => match validate_non_empty_name(&raw) {
            Some(valid) => valid,
            None => return Ok(Some(Err(CardOrBankError::InvalidCardName))),
        },
        None => existing.user_card_name.clone(),
    };

    let next_bank_account = match input.user_bank_account_id {
        Some(inner) => inner,
        None => existing.user_bank_account_id,
    };

    let validated = match validate_card_kind_fields(
        next_kind,
        input.due_date_day.or(existing.due_date_day),
        input.days_until_due_date.or(existing.days_until_due_date),
        input.min_spend.or_else(|| existing.min_spend.map(Cents::from)),
        input
            .credit_limit
            .or_else(|| existing.credit_limit.map(Cents::from)),
        next_bank_account,
    ) {
        Ok(v) => v,
        Err(err) => return Ok(Some(Err(err))),
    };

    if let Some(bank_acc_id) = validated.user_bank_account_id
        && !bank_account_owned_by_user(pool, user_id, bank_acc_id).await?
    {
        return Ok(Some(Err(CardOrBankError::BankAccountNotOwned)));
    }

    let next_active = input.active.unwrap_or(existing.active);

    let payment_dates_changed = next_kind == CardKind::Credit
        && (validated.due_date_day != existing.due_date_day
            || validated.days_until_due_date != existing.days_until_due_date);

    let mut tx = pool.begin().await?;
    let mut before_graph = snapshot_user_card_graph_tx(&mut tx, user_card_id).await?;
    let touched_cash_ids = if payment_dates_changed {
        let ids = collect_unpaid_card_cash_tx_ids_tx(&mut tx, user_id, user_card_id).await?;
        for &cid in &ids {
            before_graph.extend(snapshot_cash_tx_graph_tx(&mut tx, cid).await?);
        }
        ids
    } else {
        BTreeSet::new()
    };
    let updated = sqlx::query_as::<_, UserCardRecord>(
        "UPDATE user_cards \
         SET user_card_name = $1, card_kind = $2, due_date_day = $3, days_until_due_date = $4, \
             min_spend = $5, credit_limit = $6, user_bank_account_id = $7, active = $8, updated_at = NOW() \
         WHERE id = $9 AND user_id = $10 \
         RETURNING id, user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, \
                   min_spend, credit_limit, user_bank_account_id, active, card_transactions_count, card_transactions_total",
    )
    .bind(next_name.clone())
    .bind(next_kind.as_str())
    .bind(validated.due_date_day)
    .bind(validated.days_until_due_date)
    .bind(validated.min_spend)
    .bind(validated.credit_limit)
    .bind(validated.user_bank_account_id)
    .bind(next_active)
    .bind(user_card_id)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await;

    match updated {
        Ok(record) => {
            if payment_dates_changed
                && let (Some(due_day_i32), Some(days_until_i32)) =
                    (record.due_date_day, record.days_until_due_date)
                && let Ok(due_day) = u32::try_from(due_day_i32)
            {
                sync_card_references_and_payments_tx(
                    &mut tx,
                    user_id,
                    context_id,
                    record.id,
                    due_day,
                    i64::from(days_until_i32),
                )
                .await?;
            }
            let mut after_graph = snapshot_user_card_graph_tx(&mut tx, record.id).await?;
            for &cid in &touched_cash_ids {
                after_graph.extend(snapshot_cash_tx_graph_tx(&mut tx, cid).await?);
            }
            record_graph_diff_audit_tx(
                &mut tx,
                user_id,
                None,
                "update_user_card",
                &before_graph,
                &after_graph,
            )
            .await?;
            tx.commit().await?;
            Ok(Some(Ok(record)))
        }
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            Ok(Some(Err(CardOrBankError::DuplicateCardName)))
        }
        Err(err) => Err(DbError::Sqlx(err)),
    }
}

fn clamped_due_date_for_month(year: i32, month: i32, due_day: u32) -> NaiveDate {
    let m_u32 = u32::try_from(month.clamp(1, 12)).unwrap_or(1);
    let first = NaiveDate::from_ymd_opt(year, m_u32, 1).unwrap_or_default();
    let next = first
        .checked_add_months(chrono::Months::new(1))
        .unwrap_or(first);
    let last_day = next.pred_opt().map_or(28, |d| d.day());
    NaiveDate::from_ymd_opt(year, m_u32, due_day.clamp(1, last_day)).unwrap_or(first)
}

async fn ensure_current_cycle_reference_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_card_id: i64,
    context_id: i64,
    today_brt: NaiveDate,
    due_day: u32,
    days_until: i64,
) -> Result<(), DbError> {
    let Ok(dates) = calculate_reference_dates(today_brt, due_day, days_until) else {
        return Ok(());
    };
    let month_i32 = i32::try_from(dates.month).unwrap_or(1);
    let existing_id: Option<i64> = sqlx::query_scalar(
        r#"SELECT id FROM "references"
           WHERE context_id = $1 AND user_card_id = $2 AND month = $3 AND year = $4
           LIMIT 1"#,
    )
    .bind(context_id)
    .bind(user_card_id)
    .bind(month_i32)
    .bind(dates.year)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(ref_id) = existing_id {
        sqlx::query(
            r#"UPDATE "references"
               SET reference_closing_date = $1, reference_date = $2, updated_at = NOW()
               WHERE id = $3 AND (reference_closing_date <> $1 OR reference_date <> $2)"#,
        )
        .bind(dates.closing_date)
        .bind(dates.due_date)
        .bind(ref_id)
        .execute(&mut **tx)
        .await?;
    } else {
        sqlx::query(
            r#"INSERT INTO "references"
                   (user_card_id, context_id, month, year, reference_closing_date, reference_date, created_at, updated_at)
               VALUES ($1, $2, $3, $4, $5, $6, NOW(), NOW())"#,
        )
        .bind(user_card_id)
        .bind(context_id)
        .bind(month_i32)
        .bind(dates.year)
        .bind(dates.closing_date)
        .bind(dates.due_date)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn collect_unpaid_card_cash_tx_ids_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    user_card_id: i64,
) -> Result<BTreeSet<i64>, DbError> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT ct.id \
         FROM cash_transactions ct \
         JOIN category_transactions cat_t \
           ON cat_t.transactable_type = 'CashTransaction' AND cat_t.transactable_id = ct.id \
         JOIN categories c ON c.id = cat_t.category_id \
         WHERE ct.user_id = $1 AND ct.user_card_id = $2 \
           AND c.built_in = true AND UPPER(c.category_name) IN ('CARD PAYMENT', 'EXCHANGE RETURN') \
           AND ( \
               (UPPER(c.category_name) = 'CARD PAYMENT' AND COALESCE(ct.paid, false) = false) \
               OR EXISTS ( \
                   SELECT 1 FROM installments i \
                   WHERE i.installment_type = 'CashInstallment' \
                     AND i.cash_transaction_id = ct.id \
                     AND COALESCE(i.paid, false) = false \
               ) \
           )",
    )
    .bind(user_id)
    .bind(user_card_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(ids.into_iter().collect())
}

async fn upsert_reference_for_month_year_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_card_id: i64,
    context_id: i64,
    month: i32,
    year: i32,
    due_day: u32,
    days_until: i64,
) -> Result<NaiveDate, DbError> {
    let due_date = clamped_due_date_for_month(year, month, due_day);
    let closing_date = due_date - chrono::Duration::days(days_until);
    let existing_id: Option<i64> = sqlx::query_scalar(
        r#"SELECT id FROM "references"
           WHERE context_id = $1 AND user_card_id = $2 AND month = $3 AND year = $4
           LIMIT 1"#,
    )
    .bind(context_id)
    .bind(user_card_id)
    .bind(month)
    .bind(year)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(ref_id) = existing_id {
        sqlx::query(
            r#"UPDATE "references"
               SET reference_closing_date = $1, reference_date = $2, updated_at = NOW()
               WHERE id = $3 AND (reference_closing_date <> $1 OR reference_date <> $2)"#,
        )
        .bind(closing_date)
        .bind(due_date)
        .bind(ref_id)
        .execute(&mut **tx)
        .await?;
    } else {
        sqlx::query(
            r#"INSERT INTO "references"
                   (user_card_id, context_id, month, year, reference_closing_date, reference_date, created_at, updated_at)
               VALUES ($1, $2, $3, $4, $5, $6, NOW(), NOW())"#,
        )
        .bind(user_card_id)
        .bind(context_id)
        .bind(month)
        .bind(year)
        .bind(closing_date)
        .bind(due_date)
        .execute(&mut **tx)
        .await?;
    }
    Ok(due_date)
}

#[allow(clippy::too_many_lines)]
async fn sync_card_references_and_payments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    active_context_id: i64,
    user_card_id: i64,
    due_day: u32,
    days_until: i64,
) -> Result<(), DbError> {
    let context_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM contexts WHERE user_id = $1 ORDER BY id ASC")
            .bind(user_id)
            .fetch_all(&mut **tx)
            .await?;

    let today_brt = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    ensure_current_cycle_reference_tx(
        tx,
        user_card_id,
        active_context_id,
        today_brt,
        due_day,
        days_until,
    )
    .await?;

    for ctx_id in context_ids {
        let mut ctx_changed = false;

        let unpaid_invoices: Vec<(i64, i32, i32)> = sqlx::query_as(
            "SELECT DISTINCT ct.id, ct.month, ct.year \
             FROM cash_transactions ct \
             JOIN category_transactions cat_t \
               ON cat_t.transactable_type = 'CashTransaction' AND cat_t.transactable_id = ct.id \
             JOIN categories c ON c.id = cat_t.category_id \
             WHERE ct.context_id = $1 AND ct.user_card_id = $2 \
               AND c.built_in = true AND UPPER(c.category_name) = 'CARD PAYMENT' \
               AND COALESCE(ct.paid, false) = false",
        )
        .bind(ctx_id)
        .bind(user_card_id)
        .fetch_all(&mut **tx)
        .await?;

        for (cash_id, month, year) in unpaid_invoices {
            let new_due = upsert_reference_for_month_year_tx(
                tx,
                user_card_id,
                ctx_id,
                month,
                year,
                due_day,
                days_until,
            )
            .await?;
            let due_ts = brasilia_naive_to_utc_naive(
                new_due
                    .and_hms_opt(23, 59, 59)
                    .unwrap_or_else(|| new_due.and_hms_opt(12, 0, 0).unwrap_or_default()),
            );
            sqlx::query("UPDATE cash_transactions SET date = $1, updated_at = NOW() WHERE id = $2")
                .bind(due_ts)
                .bind(cash_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query(
                "UPDATE installments SET date = $1, updated_at = NOW() \
                 WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $2",
            )
            .bind(due_ts)
            .bind(cash_id)
            .execute(&mut **tx)
            .await?;
            ctx_changed = true;
        }

        let unpaid_ex_insts: Vec<(i64, i64, i32, i32, i32)> = sqlx::query_as(
            "SELECT i.id, ct.id, i.month, i.year, COALESCE(ct.cash_installments_count, 1) \
             FROM installments i \
             JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
             JOIN category_transactions cat_t \
               ON cat_t.transactable_type = 'CashTransaction' AND cat_t.transactable_id = ct.id \
             JOIN categories c ON c.id = cat_t.category_id \
             WHERE i.installment_type = 'CashInstallment' \
               AND ct.context_id = $1 AND ct.user_card_id = $2 \
               AND c.built_in = true AND UPPER(c.category_name) = 'EXCHANGE RETURN' \
               AND COALESCE(i.paid, false) = false",
        )
        .bind(ctx_id)
        .bind(user_card_id)
        .fetch_all(&mut **tx)
        .await?;

        for (inst_id, cash_id, month, year, inst_count) in unpaid_ex_insts {
            let ref_date: Option<NaiveDate> = sqlx::query_scalar(
                r#"SELECT reference_date FROM "references"
                   WHERE context_id = $1 AND user_card_id = $2 AND month = $3 AND year = $4
                   LIMIT 1"#,
            )
            .bind(ctx_id)
            .bind(user_card_id)
            .bind(month)
            .bind(year)
            .fetch_optional(&mut **tx)
            .await?;
            let Some(new_due) = ref_date else {
                continue;
            };
            let due_ts = brasilia_naive_to_utc_naive(
                new_due
                    .and_hms_opt(23, 59, 59)
                    .unwrap_or_else(|| new_due.and_hms_opt(12, 0, 0).unwrap_or_default()),
            );
            sqlx::query("UPDATE installments SET date = $1, updated_at = NOW() WHERE id = $2")
                .bind(due_ts)
                .bind(inst_id)
                .execute(&mut **tx)
                .await?;
            if inst_count == 1 {
                sqlx::query(
                    "UPDATE cash_transactions SET date = $1, updated_at = NOW() WHERE id = $2",
                )
                .bind(due_ts)
                .bind(cash_id)
                .execute(&mut **tx)
                .await?;
            }
            ctx_changed = true;
        }

        if ctx_changed {
            recalculate_context_balances_tx(tx, ctx_id).await?;
        }
    }

    Ok(())
}

pub async fn list_references_for_card(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    user_card_id: i64,
) -> Result<Option<Vec<ReferenceListItemRecord>>, DbError> {
    if find_owned_user_card(pool, user_id, user_card_id)
        .await?
        .is_none()
    {
        return Ok(None);
    }

    let rows = sqlx::query_as::<_, ReferenceListItemRecord>(
        r#"SELECT r.id, r.user_card_id, r.context_id, r.month, r.year,
                  r.reference_closing_date, r.reference_date,
                  EXISTS (
                      SELECT 1
                      FROM cash_transactions ct
                      JOIN category_transactions cat_t
                        ON cat_t.transactable_type = 'CashTransaction'
                       AND cat_t.transactable_id = ct.id
                      JOIN categories c ON c.id = cat_t.category_id
                      WHERE ct.context_id = r.context_id
                        AND ct.user_card_id = r.user_card_id
                        AND ct.month = r.month
                        AND ct.year = r.year
                        AND c.built_in = true
                        AND UPPER(c.category_name) = 'CARD PAYMENT'
                        AND COALESCE(ct.paid, false) = false
                  ) AS has_unpaid_invoice
           FROM "references" r
           WHERE r.user_card_id = $1 AND r.context_id = $2
           ORDER BY r.year DESC, r.month DESC, r.id DESC"#,
    )
    .bind(user_card_id)
    .bind(context_id)
    .fetch_all(pool)
    .await?;

    Ok(Some(rows))
}

pub async fn find_or_create_reference_for_date(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    user_card_id: i64,
    transaction_date: NaiveDate,
) -> Result<Option<Result<ReferenceRecord, CardOrBankError>>, DbError> {
    let Some(card) = find_owned_user_card(pool, user_id, user_card_id).await? else {
        return Ok(None);
    };

    if card.card_kind != "credit" {
        return Ok(Some(Err(CardOrBankError::NotCreditCard)));
    }

    let (Some(due_day_i32), Some(days_until_i32)) = (card.due_date_day, card.days_until_due_date)
    else {
        return Ok(Some(Err(CardOrBankError::CreditFieldsRequired)));
    };

    let Ok(due_day) = u32::try_from(due_day_i32) else {
        return Ok(Some(Err(CardOrBankError::InvalidDueDateDay)));
    };

    let Ok(dates) = calculate_reference_dates(transaction_date, due_day, i64::from(days_until_i32))
    else {
        return Ok(Some(Err(CardOrBankError::InvalidDueDateDay)));
    };

    let month_i32 = i32::try_from(dates.month).unwrap_or(1);

    let existing = sqlx::query_as::<_, ReferenceRecord>(
        r#"SELECT id, user_card_id, context_id, month, year, reference_closing_date, reference_date
           FROM "references"
           WHERE context_id = $1 AND user_card_id = $2 AND month = $3 AND year = $4
           LIMIT 1"#,
    )
    .bind(context_id)
    .bind(user_card_id)
    .bind(month_i32)
    .bind(dates.year)
    .fetch_optional(pool)
    .await?;

    if let Some(found) = existing {
        return Ok(Some(Ok(found)));
    }

    let mut tx = pool.begin().await?;
    let created = sqlx::query_as::<_, ReferenceRecord>(
        r#"INSERT INTO "references"
               (user_card_id, context_id, month, year, reference_closing_date, reference_date, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, NOW(), NOW())
           RETURNING id, user_card_id, context_id, month, year, reference_closing_date, reference_date"#,
    )
    .bind(user_card_id)
    .bind(context_id)
    .bind(month_i32)
    .bind(dates.year)
    .bind(dates.closing_date)
    .bind(dates.due_date)
    .fetch_one(&mut *tx)
    .await?;

    let after_snap: Vec<_> = snapshot_row_tx(&mut tx, "Reference", created.id)
        .await?
        .into_iter()
        .collect();
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "create_reference",
        &[],
        &after_snap,
    )
    .await?;
    tx.commit().await?;

    Ok(Some(Ok(created)))
}

async fn bank_account_owned_by_user(
    pool: &PgPool,
    user_id: i64,
    account_id: i64,
) -> Result<bool, DbError> {
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM user_bank_accounts WHERE id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind(account_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

async fn user_card_has_transactions(pool: &PgPool, user_card_id: i64) -> Result<bool, DbError> {
    let has_card_tx: Option<i64> =
        sqlx::query_scalar("SELECT id FROM card_transactions WHERE user_card_id = $1 LIMIT 1")
            .bind(user_card_id)
            .fetch_optional(pool)
            .await?;
    if has_card_tx.is_some() {
        return Ok(true);
    }

    let has_cash_tx: Option<i64> =
        sqlx::query_scalar("SELECT id FROM cash_transactions WHERE user_card_id = $1 LIMIT 1")
            .bind(user_card_id)
            .fetch_optional(pool)
            .await?;
    Ok(has_cash_tx.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_credit_debit_and_prepaid_field_invariants() {
        // Credit requires all four credit fields and no bank account
        assert_eq!(
            validate_card_kind_fields(CardKind::Credit, None, Some(7), None, None, None)
                .unwrap_err(),
            CardOrBankError::CreditFieldsRequired
        );
        assert_eq!(
            validate_card_kind_fields(
                CardKind::Credit,
                Some(10),
                Some(7),
                Some(Cents::ZERO),
                Some(Cents::new(500_000)),
                Some(1)
            )
            .unwrap_err(),
            CardOrBankError::BankAccountForbiddenForCardKind
        );
        assert!(
            validate_card_kind_fields(
                CardKind::Credit,
                Some(10),
                Some(7),
                Some(Cents::ZERO),
                Some(Cents::new(500_000)),
                None
            )
            .is_ok()
        );

        // Debit requires bank account and strips credit fields
        assert_eq!(
            validate_card_kind_fields(CardKind::Debit, None, None, None, None, None).unwrap_err(),
            CardOrBankError::DebitBankAccountRequired
        );
        let debit =
            validate_card_kind_fields(CardKind::Debit, Some(10), Some(7), None, None, Some(42))
                .unwrap();
        assert_eq!(debit.due_date_day, None);
        assert_eq!(debit.user_bank_account_id, Some(42));

        // Prepaid strips credit fields and forbids bank account
        assert_eq!(
            validate_card_kind_fields(CardKind::Prepaid, None, None, None, None, Some(42))
                .unwrap_err(),
            CardOrBankError::BankAccountForbiddenForCardKind
        );
        let prepaid =
            validate_card_kind_fields(CardKind::Prepaid, Some(10), None, None, None, None).unwrap();
        assert_eq!(prepaid.due_date_day, None);
    }
}
