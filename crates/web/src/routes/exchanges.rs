use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime};
use finance_db::{
    EntityTransactionRecord, EntityTransactionWithExchanges, ExchangeError, ExchangeItemInput,
    ExchangeRecord, UpsertEntityTransactionInput, delete_entity_transaction,
    list_entity_transactions_for_tx, upsert_entity_transaction,
};
use finance_domain::{Cents, ErrorCode, ExchangeBoundType, ExchangeType};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListEntityTransactionsQuery {
    pub transactable_type: String,
    pub transactable_id: i64,
}

#[derive(Debug, Deserialize)]
pub struct DeleteEntityTransactionQuery {
    #[serde(default)]
    pub historical_correction_confirmation: bool,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ExchangeInputDto {
    pub bound_type: ExchangeBoundType,
    pub exchange_type: ExchangeType,
    pub price: Cents,
    pub date: String,
    #[ts(optional)]
    pub month: Option<i32>,
    #[ts(optional)]
    pub year: Option<i32>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpsertEntityTransactionRequest {
    pub transactable_type: String,
    #[ts(type = "number")]
    pub transactable_id: i64,
    #[ts(type = "number")]
    pub entity_id: i64,
    pub price: Cents,
    pub price_to_be_returned: Cents,
    pub exchanges: Vec<ExchangeInputDto>,
    #[ts(optional)]
    pub historical_correction_confirmation: Option<bool>,
    #[ts(optional)]
    pub friend_notification_intent: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ExchangeDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub entity_transaction_id: i64,
    #[ts(type = "number | null")]
    pub cash_transaction_id: Option<i64>,
    pub cash_transaction_paid: Option<bool>,
    pub bound_type: String,
    pub exchange_type: String,
    pub number: i32,
    pub starting_price: Cents,
    pub price: Cents,
    pub date: String,
    pub month: i32,
    pub year: i32,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct EntityTransactionDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub entity_id: i64,
    pub transactable_type: String,
    #[ts(type = "number")]
    pub transactable_id: i64,
    pub is_payer: bool,
    pub status: String,
    pub price: Cents,
    pub price_to_be_returned: Cents,
    pub exchanges_count: i32,
    pub loan_return_percentage: f64,
    pub exchanges: Vec<ExchangeDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct EntityTransactionListResponse {
    pub entity_transactions: Vec<EntityTransactionDto>,
}

impl From<&ExchangeRecord> for ExchangeDto {
    fn from(e: &ExchangeRecord) -> Self {
        Self {
            id: e.id,
            entity_transaction_id: e.entity_transaction_id,
            cash_transaction_id: e.cash_transaction_id,
            cash_transaction_paid: e.cash_transaction_paid,
            bound_type: e.bound_type.clone(),
            exchange_type: e.exchange_type.clone(),
            number: e.number,
            starting_price: Cents::from(e.starting_price),
            price: Cents::from(e.price),
            date: finance_domain::to_brasilia(finance_domain::utc_from_naive(e.date))
                .format("%Y-%m-%dT%H:%M")
                .to_string(),
            month: e.month,
            year: e.year,
        }
    }
}

impl From<&EntityTransactionWithExchanges> for EntityTransactionDto {
    fn from(item: &EntityTransactionWithExchanges) -> Self {
        let et: &EntityTransactionRecord = &item.entity_transaction;
        Self {
            id: et.id,
            entity_id: et.entity_id,
            transactable_type: et.transactable_type.clone(),
            transactable_id: et.transactable_id,
            is_payer: et.is_payer,
            status: et.status.clone(),
            price: Cents::from(et.price),
            price_to_be_returned: Cents::from(et.price_to_be_returned),
            exchanges_count: et.exchanges_count,
            loan_return_percentage: et.loan_return_percentage,
            exchanges: item.exchanges.iter().map(ExchangeDto::from).collect(),
        }
    }
}

fn map_exchange_error(err: ExchangeError) -> ApiError {
    match err {
        ExchangeError::TransactableNotFound => ApiError::not_found("transactable"),
        ExchangeError::EntityNotFound => ApiError::not_found("entity"),
        ExchangeError::EntityTransactionNotFound => ApiError::not_found("entity_transaction"),
        other => {
            let key = match other {
                ExchangeError::InvalidTransactableType => "invalid_transactable_type",
                ExchangeError::InvalidPrice => "invalid_price",
                ExchangeError::CardBoundRequiresCreditCard => "card_bound_requires_credit_card",
                ExchangeError::PaidProjectionLocked => "paid_history_locked",
                ExchangeError::DiscountEntityForbidden => "discount_entity_forbidden",
                ExchangeError::ExchangeScheduleMismatch => "exchange_schedule_mismatch",
                ExchangeError::TransactableNotFound
                | ExchangeError::EntityNotFound
                | ExchangeError::EntityTransactionNotFound => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
        }
    }
}

pub(crate) fn parse_date_with_time(raw: &str) -> Result<(NaiveDate, Option<NaiveTime>), ApiError> {
    let trimmed = raw.trim();
    if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Ok((d, None));
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            return Ok((dt.date(), Some(dt.time())));
        }
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        let local = finance_domain::to_brasilia(dt.to_utc());
        return Ok((local.date_naive(), Some(local.time())));
    }
    Err(ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        "invalid_date",
    ))
}

pub(crate) fn parse_date(raw: &str) -> Result<NaiveDate, ApiError> {
    parse_date_with_time(raw).map(|(d, _)| d)
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListEntityTransactionsQuery>,
) -> Result<Json<EntityTransactionListResponse>, ApiError> {
    let rows = list_entity_transactions_for_tx(
        &state.db,
        active.user_id,
        active.id(),
        &query.transactable_type,
        query.transactable_id,
    )
    .await?
    .map_err(map_exchange_error)?;

    Ok(Json(EntityTransactionListResponse {
        entity_transactions: rows.iter().map(EntityTransactionDto::from).collect(),
    }))
}

pub async fn upsert(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<UpsertEntityTransactionRequest>,
) -> Result<Json<EntityTransactionDto>, ApiError> {
    active.ensure_writable()?;
    let mut exchanges = Vec::with_capacity(payload.exchanges.len());
    for item in payload.exchanges {
        let (date, time) = parse_date_with_time(&item.date)?;
        exchanges.push(ExchangeItemInput {
            bound_type: item.bound_type,
            exchange_type: item.exchange_type,
            price: item.price,
            date,
            time,
            month: item.month,
            year: item.year,
        });
    }

    let result = upsert_entity_transaction(
        &state.db,
        active.user_id,
        active.id(),
        UpsertEntityTransactionInput {
            transactable_type: payload.transactable_type,
            transactable_id: payload.transactable_id,
            entity_id: payload.entity_id,
            price: payload.price,
            price_to_be_returned: payload.price_to_be_returned,
            exchanges,
            historical_correction_confirmation: payload
                .historical_correction_confirmation
                .unwrap_or(false),
            friend_notification_intent: payload.friend_notification_intent,
        },
    )
    .await?
    .map_err(map_exchange_error)?;

    Ok(Json(EntityTransactionDto::from(&result)))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Query(query): Query<DeleteEntityTransactionQuery>,
) -> Result<StatusCode, ApiError> {
    active.ensure_writable()?;
    delete_entity_transaction(
        &state.db,
        active.user_id,
        active.id(),
        id,
        query.historical_correction_confirmation,
    )
    .await?
    .map_err(map_exchange_error)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_exchange_errors_accurately() {
        assert_eq!(
            map_exchange_error(ExchangeError::CardBoundRequiresCreditCard).error_key,
            "card_bound_requires_credit_card"
        );
        assert_eq!(
            map_exchange_error(ExchangeError::PaidProjectionLocked).error_key,
            "paid_history_locked"
        );
    }

    #[test]
    fn parses_date_datetime_and_rfc3339() {
        let expected = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        assert_eq!(parse_date("2026-12-30").unwrap(), expected);
        assert_eq!(parse_date("2026-12-30T15:00").unwrap(), expected);
        assert_eq!(parse_date("2026-12-30T15:00:00").unwrap(), expected);
        assert_eq!(parse_date("2026-12-30T15:00:00-03:00").unwrap(), expected);
        assert_eq!(
            parse_date_with_time("2026-12-30T23:59").unwrap(),
            (expected, NaiveTime::from_hms_opt(23, 59, 0))
        );
        assert_eq!(parse_date("bad").unwrap_err().error_key, "invalid_date");
    }
}
