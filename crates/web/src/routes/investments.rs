use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::NaiveDate;
use finance_db::{
    CreateInvestmentInput, InvestmentError, InvestmentIndexFilter, InvestmentIndexRow,
    InvestmentTypeRecord, UpdateInvestmentInput, create_investment, delete_investment,
    find_investment, list_investment_types, list_investments_index, update_investment,
};
use finance_domain::{Cents, ErrorCode};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::routes::card_transactions::{MonthYearCountDto, parse_csv_ids};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListInvestmentsQuery {
    pub search: Option<String>,
    pub user_bank_account_ids: Option<String>,
    pub investment_type_ids: Option<String>,
    pub month_years: Option<String>,
    pub all_month_years: Option<bool>,
    pub use_default_period: Option<bool>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InvestmentTypeDto {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    pub code: Option<String>,
    pub built_in: bool,
}

impl From<&InvestmentTypeRecord> for InvestmentTypeDto {
    fn from(r: &InvestmentTypeRecord) -> Self {
        Self {
            id: r.id,
            name: r.investment_type_name_fallback.clone(),
            code: r.investment_type_code.clone(),
            built_in: r.built_in,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InvestmentDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub context_id: i64,
    pub description: Option<String>,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub price: Cents,
    #[ts(type = "number")]
    pub user_bank_account_id: i64,
    pub user_bank_account_name: String,
    #[ts(type = "number")]
    pub investment_type_id: i64,
    pub investment_type_name: String,
    pub investment_type_code: Option<String>,
    #[ts(type = "number | null")]
    pub cash_transaction_id: Option<i64>,
    #[ts(type = "number | null")]
    pub piggy_bank_return_cash_transaction_id: Option<i64>,
    #[ts(type = "number | null")]
    pub piggy_bank_id: Option<i64>,
    pub piggy_bank_return_price: Option<Cents>,
    pub piggy_bank_iof_exempt_on: Option<String>,
}

impl From<&InvestmentIndexRow> for InvestmentDto {
    fn from(r: &InvestmentIndexRow) -> Self {
        Self {
            id: r.id,
            context_id: r.context_id,
            description: r.description.clone(),
            date: r.date.date().to_string(),
            month: r.month,
            year: r.year,
            price: Cents::from(r.price),
            user_bank_account_id: r.user_bank_account_id,
            user_bank_account_name: r.user_bank_account_name.clone(),
            investment_type_id: r.investment_type_id,
            investment_type_name: r.investment_type_name.clone(),
            investment_type_code: r.investment_type_code.clone(),
            cash_transaction_id: r.cash_transaction_id,
            piggy_bank_return_cash_transaction_id: r.piggy_bank_return_cash_transaction_id,
            piggy_bank_id: r.piggy_bank_id,
            piggy_bank_return_price: r.piggy_bank_return_price.map(Cents::from),
            piggy_bank_iof_exempt_on: r.piggy_bank_iof_exempt_on.map(|d| d.to_string()),
        }
    }
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct InvestmentListResponse {
    pub investments: Vec<InvestmentDto>,
    pub month_year_counts: Vec<MonthYearCountDto>,
    pub available_years: Vec<i32>,
    pub default_month_year: Option<i32>,
    pub active_month_years: Vec<i32>,
    pub total_filtered_cents: Cents,
    pub investment_colour: String,
    pub investment_text_colour: String,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateInvestmentRequest {
    pub description: String,
    pub date: String,
    pub price: Cents,
    #[ts(type = "number")]
    pub user_bank_account_id: i64,
    #[ts(type = "number")]
    pub investment_type_id: i64,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateInvestmentRequest {
    #[ts(optional)]
    pub description: Option<String>,
    #[ts(optional)]
    pub date: Option<String>,
    #[ts(optional)]
    pub price: Option<Cents>,
    #[ts(type = "number", optional)]
    pub user_bank_account_id: Option<i64>,
    #[ts(type = "number", optional)]
    pub investment_type_id: Option<i64>,
}

fn parse_iso_date(raw: &str) -> Result<NaiveDate, ApiError> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").map_err(|_| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_date",
        )
    })
}

fn map_investment_error(err: InvestmentError) -> ApiError {
    match err {
        InvestmentError::BankAccountNotOwned => ApiError::not_found("user_bank_account"),
        InvestmentError::InvestmentTypeNotFound => ApiError::not_found("investment_type"),
        InvestmentError::InvalidPrice => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_price",
        ),
    }
}

pub async fn list_types(
    State(state): State<AppState>,
    _active: ActiveContext,
) -> Result<Json<Vec<InvestmentTypeDto>>, ApiError> {
    let rows = list_investment_types(&state.db).await?;
    Ok(Json(rows.iter().map(InvestmentTypeDto::from).collect()))
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListInvestmentsQuery>,
) -> Result<Json<InvestmentListResponse>, ApiError> {
    let month_years = query.month_years.as_deref().map_or_default(|s| {
        parse_csv_ids(s)
            .into_iter()
            .filter_map(|v| i32::try_from(v).ok())
            .collect::<Vec<_>>()
    });

    let result = list_investments_index(
        &state.db,
        active.user_id,
        active.id(),
        &InvestmentIndexFilter {
            search: query.search,
            user_bank_account_ids: query
                .user_bank_account_ids
                .as_deref()
                .map_or_default(parse_csv_ids),
            investment_type_ids: query
                .investment_type_ids
                .as_deref()
                .map_or_default(parse_csv_ids),
            month_years,
            all_month_years: query.all_month_years.unwrap_or(false),
            use_default_period: query.use_default_period.unwrap_or(false),
        },
    )
    .await?;

    Ok(Json(InvestmentListResponse {
        investments: result.investments.iter().map(InvestmentDto::from).collect(),
        month_year_counts: result
            .month_year_counts
            .into_iter()
            .map(MonthYearCountDto::from)
            .collect(),
        available_years: result.available_years,
        default_month_year: result.default_month_year,
        active_month_years: result.active_month_years,
        total_filtered_cents: result.total_filtered_cents,
        investment_colour: result.investment_colour,
        investment_text_colour: result.investment_text_colour,
    }))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<InvestmentDto>, ApiError> {
    let row = find_investment(&state.db, active.user_id, active.id(), id)
        .await?
        .ok_or_else(|| ApiError::not_found("investment"))?;
    Ok(Json(InvestmentDto::from(&row)))
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateInvestmentRequest>,
) -> Result<(StatusCode, Json<InvestmentDto>), ApiError> {
    active.ensure_writable()?;
    let date = parse_iso_date(&payload.date)?;
    let row = create_investment(
        &state.db,
        active.user_id,
        active.id(),
        CreateInvestmentInput {
            description: payload.description,
            date,
            price: payload.price,
            user_bank_account_id: payload.user_bank_account_id,
            investment_type_id: payload.investment_type_id,
        },
    )
    .await?
    .map_err(map_investment_error)?;

    Ok((StatusCode::CREATED, Json(InvestmentDto::from(&row))))
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateInvestmentRequest>,
) -> Result<Json<InvestmentDto>, ApiError> {
    active.ensure_writable()?;
    let date = payload.date.as_deref().map(parse_iso_date).transpose()?;
    let row = update_investment(
        &state.db,
        active.user_id,
        active.id(),
        id,
        UpdateInvestmentInput {
            description: payload.description,
            date,
            price: payload.price,
            user_bank_account_id: payload.user_bank_account_id,
            investment_type_id: payload.investment_type_id,
        },
    )
    .await?
    .ok_or_else(|| ApiError::not_found("investment"))?
    .map_err(map_investment_error)?;

    Ok(Json(InvestmentDto::from(&row)))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    active.ensure_writable()?;
    let deleted = delete_investment(&state.db, active.user_id, active.id(), id).await?;
    if !deleted {
        return Err(ApiError::not_found("investment"));
    }
    Ok(StatusCode::NO_CONTENT)
}
