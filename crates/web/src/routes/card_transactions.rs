use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::NaiveDate;
use finance_db::{
    CardInstallmentRecord, CardTransactionFilter, CardTransactionRecord, CardTxError,
    CreateCardTransactionInput, UpdateCardTransactionInput, create_card_transaction,
    delete_card_transaction, find_card_transaction_with_installments, list_card_transactions,
    toggle_card_installment_paid, update_card_transaction,
};
use finance_domain::{Cents, ErrorCode};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListCardTransactionsQuery {
    pub user_card_id: Option<i64>,
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub paid: Option<bool>,
    pub search: Option<String>,
    pub category_id: Option<i64>,
    pub entity_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteCardTransactionQuery {
    #[serde(default)]
    pub historical_correction_confirmation: bool,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateCardTransactionRequest {
    #[ts(type = "number")]
    pub user_card_id: i64,
    pub description: String,
    #[ts(optional)]
    pub comment: Option<String>,
    pub date: String,
    pub price: Cents,
    #[ts(optional)]
    pub installments_count: Option<u32>,
    #[ts(optional)]
    pub paid: Option<bool>,
    #[ts(type = "number[]", optional)]
    pub category_ids: Option<Vec<i64>>,
    #[ts(type = "number[]", optional)]
    pub entity_ids: Option<Vec<i64>>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateCardTransactionRequest {
    #[ts(type = "number", optional)]
    pub user_card_id: Option<i64>,
    #[ts(optional)]
    pub description: Option<String>,
    #[ts(optional)]
    pub comment: Option<Option<String>>,
    #[ts(optional)]
    pub date: Option<String>,
    #[ts(optional)]
    pub price: Option<Cents>,
    #[ts(optional)]
    pub historical_correction_confirmation: Option<bool>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardInstallmentDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number | null")]
    pub cash_transaction_id: Option<i64>,
    pub number: i32,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub starting_price: Cents,
    pub price: Cents,
    pub paid: bool,
    pub card_installments_count: Option<i32>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardTransactionDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub context_id: i64,
    #[ts(type = "number")]
    pub user_card_id: i64,
    pub description: String,
    pub comment: Option<String>,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub starting_price: Cents,
    pub price: Cents,
    pub paid: bool,
    pub card_installments_count: i32,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardTransactionDetailResponse {
    pub transaction: CardTransactionDto,
    pub installments: Vec<CardInstallmentDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardTransactionListResponse {
    pub transactions: Vec<CardTransactionDto>,
}

impl From<&CardTransactionRecord> for CardTransactionDto {
    fn from(r: &CardTransactionRecord) -> Self {
        Self {
            id: r.id,
            context_id: r.context_id,
            user_card_id: r.user_card_id,
            description: r.description.clone(),
            comment: r.comment.clone(),
            date: r.date.date().to_string(),
            month: r.month,
            year: r.year,
            starting_price: Cents::from(r.starting_price),
            price: Cents::from(r.price),
            paid: r.paid.unwrap_or(false),
            card_installments_count: r.card_installments_count,
        }
    }
}

impl From<&CardInstallmentRecord> for CardInstallmentDto {
    fn from(i: &CardInstallmentRecord) -> Self {
        Self {
            id: i.id,
            cash_transaction_id: i.cash_transaction_id,
            number: i.number,
            date: i.date.date().to_string(),
            month: i.month,
            year: i.year,
            starting_price: Cents::from(i.starting_price),
            price: Cents::from(i.price),
            paid: i.paid.unwrap_or(false),
            card_installments_count: i.card_installments_count,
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

fn map_card_tx_error(err: CardTxError) -> ApiError {
    match err {
        CardTxError::UserCardNotOwned => ApiError::not_found("user_card"),
        CardTxError::CategoryNotOwned => ApiError::not_found("category"),
        CardTxError::EntityNotOwned => ApiError::not_found("entity"),
        other => {
            let key = match other {
                CardTxError::InvalidDescription => "invalid_description",
                CardTxError::InvalidInstallmentCount => "invalid_installment_count",
                CardTxError::InvalidPrice => "invalid_price",
                CardTxError::CreditCardFieldsMissing => "credit_fields_required",
                CardTxError::NoncreditSingleInstallment => "noncredit_single_installment",
                CardTxError::CrossKindCardChange => "cross_kind_card_change",
                CardTxError::NoncreditCardAdvance => "noncredit_card_advance",
                CardTxError::PaidHistoryLocked => "paid_history_locked",
                CardTxError::PaidHistoryDateInvalid => "paid_history_date_invalid",
                CardTxError::PaidHistoryDestroyForbidden => "paid_history_destroy_forbidden",
                CardTxError::UserCardNotOwned
                | CardTxError::CategoryNotOwned
                | CardTxError::EntityNotOwned => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
        }
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListCardTransactionsQuery>,
) -> Result<Json<CardTransactionListResponse>, ApiError> {
    let filter = CardTransactionFilter {
        user_card_id: query.user_card_id,
        year: query.year,
        month: query.month,
        paid: query.paid,
        search: query.search,
        category_id: query.category_id,
        entity_id: query.entity_id,
    };

    let rows = list_card_transactions(&state.db, active.user_id, active.id(), &filter).await?;
    Ok(Json(CardTransactionListResponse {
        transactions: rows.iter().map(CardTransactionDto::from).collect(),
    }))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<CardTransactionDetailResponse>, ApiError> {
    let (parent, installments) =
        find_card_transaction_with_installments(&state.db, active.user_id, active.id(), id)
            .await?
            .ok_or_else(|| ApiError::not_found("card_transaction"))?;

    Ok(Json(CardTransactionDetailResponse {
        transaction: CardTransactionDto::from(&parent),
        installments: installments.iter().map(CardInstallmentDto::from).collect(),
    }))
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateCardTransactionRequest>,
) -> Result<(StatusCode, Json<CardTransactionDetailResponse>), ApiError> {
    active.ensure_writable()?;
    let date = parse_date(&payload.date)?;

    let (parent, installments) = create_card_transaction(
        &state.db,
        active.user_id,
        active.id(),
        CreateCardTransactionInput {
            user_card_id: payload.user_card_id,
            description: payload.description,
            comment: payload.comment,
            date,
            price: payload.price,
            installments_count: payload.installments_count.unwrap_or(1),
            paid: payload.paid,
            category_ids: payload.category_ids.unwrap_or_default(),
            entity_ids: payload.entity_ids.unwrap_or_default(),
        },
    )
    .await?
    .map_err(map_card_tx_error)?;

    Ok((
        StatusCode::CREATED,
        Json(CardTransactionDetailResponse {
            transaction: CardTransactionDto::from(&parent),
            installments: installments.iter().map(CardInstallmentDto::from).collect(),
        }),
    ))
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateCardTransactionRequest>,
) -> Result<Json<CardTransactionDetailResponse>, ApiError> {
    active.ensure_writable()?;

    let date = match payload.date {
        Some(raw) => Some(parse_date(&raw)?),
        None => None,
    };

    let (parent, installments) = update_card_transaction(
        &state.db,
        active.user_id,
        active.id(),
        id,
        UpdateCardTransactionInput {
            user_card_id: payload.user_card_id,
            description: payload.description,
            comment: payload.comment,
            date,
            price: payload.price,
            historical_correction_confirmation: payload
                .historical_correction_confirmation
                .unwrap_or(false),
        },
    )
    .await?
    .ok_or_else(|| ApiError::not_found("card_transaction"))?
    .map_err(map_card_tx_error)?;

    Ok(Json(CardTransactionDetailResponse {
        transaction: CardTransactionDto::from(&parent),
        installments: installments.iter().map(CardInstallmentDto::from).collect(),
    }))
}

pub async fn toggle_installment_paid(
    State(state): State<AppState>,
    active: ActiveContext,
    Path((id, inst_id)): Path<(i64, i64)>,
) -> Result<Json<CardTransactionDetailResponse>, ApiError> {
    active.ensure_writable()?;

    let (parent, installments) =
        toggle_card_installment_paid(&state.db, active.user_id, active.id(), id, inst_id)
            .await?
            .ok_or_else(|| ApiError::not_found("card_installment"))?;

    Ok(Json(CardTransactionDetailResponse {
        transaction: CardTransactionDto::from(&parent),
        installments: installments.iter().map(CardInstallmentDto::from).collect(),
    }))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Query(query): Query<DeleteCardTransactionQuery>,
) -> Result<StatusCode, ApiError> {
    active.ensure_writable()?;

    delete_card_transaction(
        &state.db,
        active.user_id,
        active.id(),
        id,
        query.historical_correction_confirmation,
    )
    .await?
    .ok_or_else(|| ApiError::not_found("card_transaction"))?
    .map_err(map_card_tx_error)?;

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_card_tx_errors_and_dates() {
        assert!(parse_date("2026-12-15").is_ok());
        assert_eq!(parse_date("bad").unwrap_err().error_key, "invalid_date");
        assert_eq!(
            map_card_tx_error(CardTxError::NoncreditSingleInstallment).error_key,
            "noncredit_single_installment"
        );
        assert_eq!(
            map_card_tx_error(CardTxError::CrossKindCardChange).error_key,
            "cross_kind_card_change"
        );
        assert_eq!(
            map_card_tx_error(CardTxError::NoncreditCardAdvance).error_key,
            "noncredit_card_advance"
        );
    }
}
