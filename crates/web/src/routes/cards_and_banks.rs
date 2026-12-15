use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::NaiveDate;
use finance_db::{
    BankRecord, CardOrBankError, CardRecord, CreateBankAccountInput, CreateUserCardInput,
    ReferenceRecord, UpdateUserCardInput, UserBankAccountRecord, UserCardRecord,
    create_user_bank_account, create_user_card, find_or_create_reference_for_date, list_banks,
    list_cards, list_references_for_card, list_user_bank_accounts, list_user_cards,
    set_user_bank_account_active, update_user_card,
};
use finance_domain::{CardKind, Cents, ErrorCode};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::auth::BearerAuth;
use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BankDto {
    #[ts(type = "number")]
    pub id: i64,
    pub bank_name: String,
    pub bank_code: i32,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardDto {
    #[ts(type = "number")]
    pub id: i64,
    pub card_name: String,
    #[ts(type = "number")]
    pub bank_id: i64,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct UserBankAccountDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub bank_id: i64,
    pub name: Option<String>,
    pub agency_number: Option<i32>,
    pub account_number: Option<i32>,
    pub active: bool,
    pub balance: Cents,
    pub cash_transactions_count: i32,
    pub cash_transactions_total: Cents,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct UserCardDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub card_id: i64,
    pub name: String,
    pub card_kind: String,
    pub due_date_day: Option<i32>,
    pub days_until_due_date: Option<i32>,
    pub min_spend: Option<Cents>,
    pub credit_limit: Option<Cents>,
    #[ts(type = "number | null")]
    pub user_bank_account_id: Option<i64>,
    pub active: bool,
    pub card_transactions_count: i32,
    pub card_transactions_total: Cents,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ReferenceDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub user_card_id: i64,
    #[ts(type = "number")]
    pub context_id: i64,
    pub month: i32,
    pub year: i32,
    pub reference_closing_date: String,
    pub reference_date: String,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateUserBankAccountRequest {
    #[ts(type = "number")]
    pub bank_id: i64,
    pub name: String,
    #[ts(optional)]
    pub agency_number: Option<i32>,
    #[ts(optional)]
    pub account_number: Option<i32>,
    #[ts(optional)]
    pub initial_balance: Option<Cents>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct SetActiveRequest {
    pub active: bool,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateUserCardRequest {
    #[ts(type = "number")]
    pub card_id: i64,
    #[ts(optional)]
    pub name: Option<String>,
    pub card_kind: String,
    #[ts(optional)]
    pub due_date_day: Option<i32>,
    #[ts(optional)]
    pub days_until_due_date: Option<i32>,
    #[ts(optional)]
    pub min_spend: Option<Cents>,
    #[ts(optional)]
    pub credit_limit: Option<Cents>,
    #[ts(type = "number | null", optional)]
    pub user_bank_account_id: Option<i64>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateUserCardRequest {
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    pub card_kind: Option<String>,
    #[ts(optional)]
    pub due_date_day: Option<i32>,
    #[ts(optional)]
    pub days_until_due_date: Option<i32>,
    #[ts(optional)]
    pub min_spend: Option<Cents>,
    #[ts(optional)]
    pub credit_limit: Option<Cents>,
    #[ts(type = "number | null", optional)]
    pub user_bank_account_id: Option<Option<i64>>,
    #[ts(optional)]
    pub active: Option<bool>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ResolveReferenceRequest {
    pub date: String,
}

impl From<&BankRecord> for BankDto {
    fn from(b: &BankRecord) -> Self {
        Self {
            id: b.id,
            bank_name: b.bank_name.clone(),
            bank_code: b.bank_code,
        }
    }
}

impl From<&CardRecord> for CardDto {
    fn from(c: &CardRecord) -> Self {
        Self {
            id: c.id,
            card_name: c.card_name.clone(),
            bank_id: c.bank_id,
        }
    }
}

impl From<&UserBankAccountRecord> for UserBankAccountDto {
    fn from(a: &UserBankAccountRecord) -> Self {
        Self {
            id: a.id,
            bank_id: a.bank_id,
            name: a.user_bank_account_name.clone(),
            agency_number: a.agency_number,
            account_number: a.account_number,
            active: a.active,
            balance: Cents::from(a.balance),
            cash_transactions_count: a.cash_transactions_count,
            cash_transactions_total: Cents::from(a.cash_transactions_total),
        }
    }
}

impl From<&UserCardRecord> for UserCardDto {
    fn from(c: &UserCardRecord) -> Self {
        Self {
            id: c.id,
            card_id: c.card_id,
            name: c.user_card_name.clone(),
            card_kind: c.card_kind.clone(),
            due_date_day: c.due_date_day,
            days_until_due_date: c.days_until_due_date,
            min_spend: c.min_spend.map(Cents::from),
            credit_limit: c.credit_limit.map(Cents::from),
            user_bank_account_id: c.user_bank_account_id,
            active: c.active,
            card_transactions_count: c.card_transactions_count,
            card_transactions_total: Cents::from(c.card_transactions_total),
        }
    }
}

impl From<&ReferenceRecord> for ReferenceDto {
    fn from(r: &ReferenceRecord) -> Self {
        Self {
            id: r.id,
            user_card_id: r.user_card_id,
            context_id: r.context_id,
            month: r.month,
            year: r.year,
            reference_closing_date: r.reference_closing_date.to_string(),
            reference_date: r.reference_date.to_string(),
        }
    }
}

fn map_card_bank_error(err: CardOrBankError) -> ApiError {
    match err {
        CardOrBankError::BankNotFound => ApiError::not_found("bank"),
        CardOrBankError::CardNotFound => ApiError::not_found("card"),
        CardOrBankError::BankAccountNotOwned => ApiError::not_found("user_bank_account"),
        CardOrBankError::DuplicateCardName => ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::Conflict,
            "user_card_name_taken",
        ),
        other => {
            let key = match other {
                CardOrBankError::InvalidBankAccountName => "invalid_bank_account_name",
                CardOrBankError::InvalidCardKind => "invalid_card_kind",
                CardOrBankError::InvalidCardName => "invalid_card_name",
                CardOrBankError::CreditFieldsRequired => "credit_fields_required",
                CardOrBankError::InvalidDueDateDay => "invalid_due_date_day",
                CardOrBankError::InvalidDaysUntilDueDate => "invalid_days_until_due_date",
                CardOrBankError::InvalidCreditAmount => "invalid_credit_amount",
                CardOrBankError::DebitBankAccountRequired => "debit_bank_account_required",
                CardOrBankError::BankAccountForbiddenForCardKind => {
                    "bank_account_forbidden_for_card_kind"
                }
                CardOrBankError::CardKindLockedByUsage => "card_kind_locked_by_usage",
                CardOrBankError::NotCreditCard => "not_credit_card",
                CardOrBankError::BankNotFound
                | CardOrBankError::CardNotFound
                | CardOrBankError::BankAccountNotOwned
                | CardOrBankError::DuplicateCardName => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
        }
    }
}

pub async fn banks_index(
    State(state): State<AppState>,
    _auth: BearerAuth,
) -> Result<Json<Vec<BankDto>>, ApiError> {
    let rows = list_banks(&state.db).await?;
    Ok(Json(rows.iter().map(BankDto::from).collect()))
}

pub async fn cards_index(
    State(state): State<AppState>,
    _auth: BearerAuth,
) -> Result<Json<Vec<CardDto>>, ApiError> {
    let rows = list_cards(&state.db).await?;
    Ok(Json(rows.iter().map(CardDto::from).collect()))
}

pub async fn bank_accounts_index(
    State(state): State<AppState>,
    auth: BearerAuth,
) -> Result<Json<Vec<UserBankAccountDto>>, ApiError> {
    let rows = list_user_bank_accounts(&state.db, auth.user_id).await?;
    Ok(Json(rows.iter().map(UserBankAccountDto::from).collect()))
}

pub async fn bank_accounts_create(
    State(state): State<AppState>,
    auth: BearerAuth,
    Json(payload): Json<CreateUserBankAccountRequest>,
) -> Result<(StatusCode, Json<UserBankAccountDto>), ApiError> {
    let created = create_user_bank_account(
        &state.db,
        auth.user_id,
        CreateBankAccountInput {
            bank_id: payload.bank_id,
            name: payload.name,
            agency_number: payload.agency_number,
            account_number: payload.account_number,
            initial_balance: payload.initial_balance.unwrap_or(Cents::ZERO),
        },
    )
    .await?
    .map_err(map_card_bank_error)?;

    Ok((StatusCode::CREATED, Json(UserBankAccountDto::from(&created))))
}

pub async fn bank_accounts_set_active(
    State(state): State<AppState>,
    auth: BearerAuth,
    Path(id): Path<i64>,
    Json(payload): Json<SetActiveRequest>,
) -> Result<Json<UserBankAccountDto>, ApiError> {
    let updated = set_user_bank_account_active(&state.db, auth.user_id, id, payload.active)
        .await?
        .ok_or_else(|| ApiError::not_found("user_bank_account"))?;
    Ok(Json(UserBankAccountDto::from(&updated)))
}

pub async fn user_cards_index(
    State(state): State<AppState>,
    auth: BearerAuth,
) -> Result<Json<Vec<UserCardDto>>, ApiError> {
    let rows = list_user_cards(&state.db, auth.user_id).await?;
    Ok(Json(rows.iter().map(UserCardDto::from).collect()))
}

pub async fn user_cards_create(
    State(state): State<AppState>,
    auth: BearerAuth,
    Json(payload): Json<CreateUserCardRequest>,
) -> Result<(StatusCode, Json<UserCardDto>), ApiError> {
    let card_kind = CardKind::parse(&payload.card_kind)
        .ok_or_else(|| map_card_bank_error(CardOrBankError::InvalidCardKind))?;

    let created = create_user_card(
        &state.db,
        auth.user_id,
        CreateUserCardInput {
            card_id: payload.card_id,
            name: payload.name,
            card_kind,
            due_date_day: payload.due_date_day,
            days_until_due_date: payload.days_until_due_date,
            min_spend: payload.min_spend,
            credit_limit: payload.credit_limit,
            user_bank_account_id: payload.user_bank_account_id,
        },
    )
    .await?
    .map_err(map_card_bank_error)?;

    Ok((StatusCode::CREATED, Json(UserCardDto::from(&created))))
}

pub async fn user_cards_update(
    State(state): State<AppState>,
    auth: BearerAuth,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateUserCardRequest>,
) -> Result<Json<UserCardDto>, ApiError> {
    let card_kind = match payload.card_kind {
        Some(raw) => Some(
            CardKind::parse(&raw)
                .ok_or_else(|| map_card_bank_error(CardOrBankError::InvalidCardKind))?,
        ),
        None => None,
    };

    let updated = update_user_card(
        &state.db,
        auth.user_id,
        id,
        UpdateUserCardInput {
            name: payload.name,
            card_kind,
            due_date_day: payload.due_date_day,
            days_until_due_date: payload.days_until_due_date,
            min_spend: payload.min_spend,
            credit_limit: payload.credit_limit,
            user_bank_account_id: payload.user_bank_account_id,
            active: payload.active,
        },
    )
    .await?
    .ok_or_else(|| ApiError::not_found("user_card"))?
    .map_err(map_card_bank_error)?;

    Ok(Json(UserCardDto::from(&updated)))
}

pub async fn user_card_references_index(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<Vec<ReferenceDto>>, ApiError> {
    let rows = list_references_for_card(&state.db, active.user_id, active.id(), id)
        .await?
        .ok_or_else(|| ApiError::not_found("user_card"))?;

    Ok(Json(rows.iter().map(ReferenceDto::from).collect()))
}

pub async fn user_card_references_resolve(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<ResolveReferenceRequest>,
) -> Result<Json<ReferenceDto>, ApiError> {
    active.ensure_writable()?;

    let date = NaiveDate::parse_from_str(payload.date.trim(), "%Y-%m-%d").map_err(|_| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_date",
        )
    })?;

    let reference =
        find_or_create_reference_for_date(&state.db, active.user_id, active.id(), id, date)
            .await?
            .ok_or_else(|| ApiError::not_found("user_card"))?
            .map_err(map_card_bank_error)?;

    Ok(Json(ReferenceDto::from(&reference)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_card_and_bank_errors_to_expected_http_statuses() {
        assert_eq!(
            map_card_bank_error(CardOrBankError::DuplicateCardName).status,
            StatusCode::CONFLICT
        );
        assert_eq!(
            map_card_bank_error(CardOrBankError::CardKindLockedByUsage).error_key,
            "card_kind_locked_by_usage"
        );
        assert_eq!(
            map_card_bank_error(CardOrBankError::BankAccountNotOwned).status,
            StatusCode::NOT_FOUND
        );
    }
}
