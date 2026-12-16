use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::NaiveDate;
use finance_db::{
    CashInstallmentRecord, CashTransactionFilter, CashTransactionRecord, CashTxError,
    CreateCashTransactionInput, UpdateCashTransactionInput, create_cash_transaction,
    delete_cash_transaction, find_cash_transaction_with_installments, list_cash_transactions,
    toggle_cash_installment_paid, update_cash_transaction,
};
use finance_domain::{Cents, ErrorCode};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListCashTransactionsQuery {
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub paid: Option<bool>,
    pub search: Option<String>,
    pub user_bank_account_id: Option<i64>,
    pub category_id: Option<i64>,
    pub entity_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteCashTransactionQuery {
    #[serde(default)]
    pub historical_correction_confirmation: bool,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateCashTransactionRequest {
    pub description: String,
    #[ts(optional)]
    pub comment: Option<String>,
    pub date: String,
    pub price: Cents,
    #[ts(optional)]
    pub installments_count: Option<u32>,
    #[ts(optional)]
    pub paid: Option<bool>,
    #[ts(type = "number | null", optional)]
    pub user_bank_account_id: Option<i64>,
    #[ts(type = "number[]", optional)]
    pub category_ids: Option<Vec<i64>>,
    #[ts(type = "number[]", optional)]
    pub entity_ids: Option<Vec<i64>>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateCashTransactionRequest {
    #[ts(optional)]
    pub description: Option<String>,
    #[ts(optional)]
    pub comment: Option<Option<String>>,
    #[ts(optional)]
    pub date: Option<String>,
    #[ts(optional)]
    pub price: Option<Cents>,
    #[ts(type = "number | null", optional)]
    pub user_bank_account_id: Option<Option<i64>>,
    #[ts(optional)]
    pub historical_correction_confirmation: Option<bool>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashInstallmentDto {
    #[ts(type = "number")]
    pub id: i64,
    pub number: i32,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub starting_price: Cents,
    pub price: Cents,
    pub balance: Option<Cents>,
    pub paid: bool,
    pub order_id: Option<i32>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashTransactionDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub context_id: i64,
    pub description: String,
    pub comment: Option<String>,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub starting_price: Cents,
    pub price: Cents,
    pub paid: bool,
    pub cash_transaction_type: Option<String>,
    pub cash_installments_count: i32,
    #[ts(type = "number | null")]
    pub user_card_id: Option<i64>,
    #[ts(type = "number | null")]
    pub user_bank_account_id: Option<i64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashTransactionDetailResponse {
    pub transaction: CashTransactionDto,
    pub installments: Vec<CashInstallmentDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashTransactionListResponse {
    pub transactions: Vec<CashTransactionDto>,
}

impl From<&CashTransactionRecord> for CashTransactionDto {
    fn from(r: &CashTransactionRecord) -> Self {
        Self {
            id: r.id,
            context_id: r.context_id,
            description: r.description.clone(),
            comment: r.comment.clone(),
            date: r.date.date().to_string(),
            month: r.month,
            year: r.year,
            starting_price: Cents::from(r.starting_price),
            price: Cents::from(r.price),
            paid: r.paid.unwrap_or(false),
            cash_transaction_type: r.cash_transaction_type.clone(),
            cash_installments_count: r.cash_installments_count,
            user_card_id: r.user_card_id,
            user_bank_account_id: r.user_bank_account_id,
        }
    }
}

impl From<&CashInstallmentRecord> for CashInstallmentDto {
    fn from(i: &CashInstallmentRecord) -> Self {
        Self {
            id: i.id,
            number: i.number,
            date: i.date.date().to_string(),
            month: i.month,
            year: i.year,
            starting_price: Cents::from(i.starting_price),
            price: Cents::from(i.price),
            balance: i.balance.map(Cents::from),
            paid: i.paid.unwrap_or(false),
            order_id: i.order_id,
        }
    }
}

fn parse_date(raw: &str) -> Result<NaiveDate, ApiError> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").map_err(|_| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_date",
        )
    })
}

fn map_cash_tx_error(err: CashTxError) -> ApiError {
    match err {
        CashTxError::BankAccountNotOwned => ApiError::not_found("user_bank_account"),
        CashTxError::CategoryNotOwned => ApiError::not_found("category"),
        CashTxError::EntityNotOwned => ApiError::not_found("entity"),
        other => {
            let key = match other {
                CashTxError::InvalidDescription => "invalid_description",
                CashTxError::InvalidInstallmentCount => "invalid_installment_count",
                CashTxError::InvalidPrice => "invalid_price",
                CashTxError::PaidHistoryLocked => "paid_history_locked",
                CashTxError::PaidHistoryDateInvalid => "paid_history_date_invalid",
                CashTxError::PaidHistoryDestroyForbidden => "paid_history_destroy_forbidden",
                CashTxError::BankAccountNotOwned
                | CashTxError::CategoryNotOwned
                | CashTxError::EntityNotOwned => {
                    unreachable!()
                }
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
        }
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListCashTransactionsQuery>,
) -> Result<Json<CashTransactionListResponse>, ApiError> {
    let filter = CashTransactionFilter {
        year: query.year,
        month: query.month,
        paid: query.paid,
        search: query.search,
        user_bank_account_id: query.user_bank_account_id,
        category_id: query.category_id,
        entity_id: query.entity_id,
    };

    let rows = list_cash_transactions(&state.db, active.user_id, active.id(), &filter).await?;
    Ok(Json(CashTransactionListResponse {
        transactions: rows.iter().map(CashTransactionDto::from).collect(),
    }))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<CashTransactionDetailResponse>, ApiError> {
    let (parent, installments) =
        find_cash_transaction_with_installments(&state.db, active.user_id, active.id(), id)
            .await?
            .ok_or_else(|| ApiError::not_found("cash_transaction"))?;

    Ok(Json(CashTransactionDetailResponse {
        transaction: CashTransactionDto::from(&parent),
        installments: installments.iter().map(CashInstallmentDto::from).collect(),
    }))
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateCashTransactionRequest>,
) -> Result<(StatusCode, Json<CashTransactionDetailResponse>), ApiError> {
    active.ensure_writable()?;
    let date = parse_date(&payload.date)?;

    let (parent, installments) = create_cash_transaction(
        &state.db,
        active.user_id,
        active.id(),
        CreateCashTransactionInput {
            description: payload.description,
            comment: payload.comment,
            date,
            price: payload.price,
            installments_count: payload.installments_count.unwrap_or(1),
            paid: payload.paid,
            user_bank_account_id: payload.user_bank_account_id,
            category_ids: payload.category_ids.unwrap_or_default(),
            entity_ids: payload.entity_ids.unwrap_or_default(),
        },
    )
    .await?
    .map_err(map_cash_tx_error)?;

    Ok((
        StatusCode::CREATED,
        Json(CashTransactionDetailResponse {
            transaction: CashTransactionDto::from(&parent),
            installments: installments.iter().map(CashInstallmentDto::from).collect(),
        }),
    ))
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateCashTransactionRequest>,
) -> Result<Json<CashTransactionDetailResponse>, ApiError> {
    active.ensure_writable()?;

    let date = match payload.date {
        Some(raw) => Some(parse_date(&raw)?),
        None => None,
    };

    let (parent, installments) = update_cash_transaction(
        &state.db,
        active.user_id,
        active.id(),
        id,
        UpdateCashTransactionInput {
            description: payload.description,
            comment: payload.comment,
            date,
            price: payload.price,
            user_bank_account_id: payload.user_bank_account_id,
            historical_correction_confirmation: payload
                .historical_correction_confirmation
                .unwrap_or(false),
        },
    )
    .await?
    .ok_or_else(|| ApiError::not_found("cash_transaction"))?
    .map_err(map_cash_tx_error)?;

    Ok(Json(CashTransactionDetailResponse {
        transaction: CashTransactionDto::from(&parent),
        installments: installments.iter().map(CashInstallmentDto::from).collect(),
    }))
}

pub async fn toggle_installment_paid(
    State(state): State<AppState>,
    active: ActiveContext,
    Path((id, inst_id)): Path<(i64, i64)>,
) -> Result<Json<CashTransactionDetailResponse>, ApiError> {
    active.ensure_writable()?;

    let (parent, installments) =
        toggle_cash_installment_paid(&state.db, active.user_id, active.id(), id, inst_id)
            .await?
            .ok_or_else(|| ApiError::not_found("cash_installment"))?;

    Ok(Json(CashTransactionDetailResponse {
        transaction: CashTransactionDto::from(&parent),
        installments: installments.iter().map(CashInstallmentDto::from).collect(),
    }))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Query(query): Query<DeleteCashTransactionQuery>,
) -> Result<StatusCode, ApiError> {
    active.ensure_writable()?;

    delete_cash_transaction(
        &state.db,
        active.user_id,
        active.id(),
        id,
        query.historical_correction_confirmation,
    )
    .await?
    .ok_or_else(|| ApiError::not_found("cash_transaction"))?
    .map_err(map_cash_tx_error)?;

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_cash_tx_errors_and_dates() {
        assert!(parse_date("2026-12-15").is_ok());
        assert_eq!(parse_date("15/12/2026").unwrap_err().error_key, "invalid_date");
        assert_eq!(
            map_cash_tx_error(CashTxError::PaidHistoryLocked).error_key,
            "paid_history_locked"
        );
        assert_eq!(
            map_cash_tx_error(CashTxError::PaidHistoryDestroyForbidden).status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
}
