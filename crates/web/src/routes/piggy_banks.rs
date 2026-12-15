use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::NaiveDate;
use finance_db::{
    ApplyReconciliationInput, CreatePiggyBankInput, PiggyBankDetail, PiggyBankError,
    PreviewReconciliationInput, ReconciliationApplyResult, ReconciliationPlan,
    UpdatePiggyBankInput, apply_piggy_bank_reconciliation, create_piggy_bank, delete_piggy_bank,
    find_piggy_bank, list_piggy_banks, preview_piggy_bank_reconciliation, update_piggy_bank,
};
use finance_domain::{
    Cents, ErrorCode, IofStatus, ReconciliationApplyStatus, ReconciliationPlanStatus,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PiggyBankDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub source_cash_transaction_id: i64,
    #[ts(type = "number | null")]
    pub return_cash_transaction_id: Option<i64>,
    pub return_date: String,
    pub return_price: Cents,
    pub iof_exempt_on: Option<String>,
    pub iof_status: IofStatus,
    #[ts(type = "number | null")]
    pub days_until_iof_exempt: Option<i64>,
    pub source_description: String,
    pub source_date: String,
    pub source_price: Cents,
    pub source_paid: bool,
    pub return_description: Option<String>,
    pub return_paid: bool,
    pub return_total_price: Option<Cents>,
    pub return_paid_cents: Cents,
    pub return_remaining_cents: Cents,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct PiggyBankListResponse {
    pub piggy_banks: Vec<PiggyBankDto>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreatePiggyBankRequest {
    #[ts(type = "number")]
    pub source_cash_transaction_id: i64,
    #[ts(type = "number | null", optional)]
    pub return_cash_transaction_id: Option<i64>,
    pub return_date: String,
    pub return_price: Cents,
    #[ts(optional)]
    pub iof_exempt_on: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdatePiggyBankRequest {
    #[ts(optional)]
    pub return_date: Option<String>,
    #[ts(optional)]
    pub return_price: Option<Cents>,
    #[ts(optional)]
    pub iof_exempt_on: Option<Option<String>>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct PreviewReconciliationRequest {
    #[ts(type = "number")]
    pub return_cash_transaction_id: i64,
    pub observed_net_cents: Cents,
    pub observed_on: String,
    #[ts(optional)]
    pub installment_date: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ApplyReconciliationRequest {
    #[ts(type = "number")]
    pub return_cash_transaction_id: i64,
    pub observed_net_cents: Cents,
    pub observed_on: String,
    #[ts(optional)]
    pub installment_date: Option<String>,
    pub digest: String,
    #[ts(optional)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ReconciliationPlanDto {
    pub status: ReconciliationPlanStatus,
    pub reason_code: Option<String>,
    pub issues: Vec<String>,
    #[ts(type = "number")]
    pub return_cash_transaction_id: i64,
    #[ts(type = "number | null")]
    pub investment_type_id: Option<i64>,
    pub observed_on: String,
    pub installment_date: Option<String>,
    pub recorded_remaining_cents: Cents,
    pub observed_net_cents: Cents,
    pub delta_cents: Cents,
    pub lifetime_recorded_cents: Cents,
    pub paid_cents: Cents,
    pub resulting_lifetime_cents: Cents,
    pub digest: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ReconciliationApplyResponseDto {
    pub status: ReconciliationApplyStatus,
    pub reason_code: Option<String>,
    pub plan: ReconciliationPlanDto,
    #[ts(type = "number | null")]
    pub investment_id: Option<i64>,
    pub audit_operation_id: Option<String>,
}

impl From<PiggyBankDetail> for PiggyBankDto {
    fn from(d: PiggyBankDetail) -> Self {
        Self {
            id: d.id,
            source_cash_transaction_id: d.source_cash_transaction_id,
            return_cash_transaction_id: d.return_cash_transaction_id,
            return_date: d.return_date.date().to_string(),
            return_price: Cents::from(d.return_price),
            iof_exempt_on: d.iof_exempt_on.map(|x| x.to_string()),
            iof_status: d.iof_status,
            days_until_iof_exempt: d.days_until_iof_exempt,
            source_description: d.source_description,
            source_date: d.source_date.date().to_string(),
            source_price: Cents::from(d.source_price),
            source_paid: d.source_paid,
            return_description: d.return_description,
            return_paid: d.return_paid,
            return_total_price: d.return_total_price.map(Cents::from),
            return_paid_cents: Cents::new(d.return_paid_cents),
            return_remaining_cents: Cents::new(d.return_remaining_cents),
        }
    }
}

impl From<ReconciliationPlan> for ReconciliationPlanDto {
    fn from(p: ReconciliationPlan) -> Self {
        Self {
            status: p.status,
            reason_code: p.reason_code,
            issues: p.issues,
            return_cash_transaction_id: p.return_cash_transaction_id,
            investment_type_id: p.investment_type_id,
            observed_on: p.observed_on.to_string(),
            installment_date: p.installment_date.map(|d| d.to_string()),
            recorded_remaining_cents: Cents::new(p.recorded_remaining_cents),
            observed_net_cents: Cents::new(p.observed_net_cents),
            delta_cents: Cents::new(p.delta_cents),
            lifetime_recorded_cents: Cents::new(p.lifetime_recorded_cents),
            paid_cents: Cents::new(p.paid_cents),
            resulting_lifetime_cents: Cents::new(p.resulting_lifetime_cents),
            digest: p.digest,
        }
    }
}

impl From<ReconciliationApplyResult> for ReconciliationApplyResponseDto {
    fn from(r: ReconciliationApplyResult) -> Self {
        Self {
            status: r.status,
            reason_code: r.reason_code,
            plan: r.plan.into(),
            investment_id: r.investment_id,
            audit_operation_id: r.audit_operation_id.map(|u| u.to_string()),
        }
    }
}

fn parse_date(raw: &str, field: &str) -> Result<NaiveDate, ApiError> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").map_err(|_| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            format!("invalid_{field}"),
        )
        .with_detail(format!("{field} must be YYYY-MM-DD"))
    })
}

fn map_pb_err(err: PiggyBankError) -> ApiError {
    match err {
        PiggyBankError::NotFound => ApiError::not_found("piggy_bank"),
        PiggyBankError::SourceTransactionNotFound => ApiError::not_found("source_cash_transaction"),
        PiggyBankError::SourceAlreadyLinked => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "source_already_linked",
        )
        .with_detail(err.to_string()),
        PiggyBankError::InvalidReturnGroup => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_return_group",
        )
        .with_detail(err.to_string()),
        PiggyBankError::InvalidReturnPrice => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_return_price",
        )
        .with_detail(err.to_string()),
        PiggyBankError::InsufficientForPaidHistory | PiggyBankError::PaidHistoryLocked => {
            ApiError::new(
                StatusCode::CONFLICT,
                ErrorCode::Conflict,
                "paid_history_locked",
            )
            .with_detail(err.to_string())
        }
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
) -> Result<Json<PiggyBankListResponse>, ApiError> {
    let items = list_piggy_banks(&state.db, active.user_id, active.id()).await?;
    Ok(Json(PiggyBankListResponse {
        piggy_banks: items.into_iter().map(Into::into).collect(),
    }))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<PiggyBankDto>, ApiError> {
    let item = find_piggy_bank(&state.db, active.user_id, active.id(), id)
        .await?
        .ok_or_else(|| ApiError::not_found("piggy_bank"))?;
    Ok(Json(item.into()))
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(body): Json<CreatePiggyBankRequest>,
) -> Result<(StatusCode, Json<PiggyBankDto>), ApiError> {
    active.ensure_writable()?;
    let return_date = parse_date(&body.return_date, "return_date")?;
    let iof_exempt_on = body
        .iof_exempt_on
        .as_deref()
        .map(|raw| parse_date(raw, "iof_exempt_on"))
        .transpose()?;

    let detail = create_piggy_bank(
        &state.db,
        active.user_id,
        active.id(),
        CreatePiggyBankInput {
            source_cash_transaction_id: body.source_cash_transaction_id,
            return_cash_transaction_id: body.return_cash_transaction_id,
            return_date,
            return_price: body.return_price,
            iof_exempt_on,
        },
    )
    .await?
    .map_err(map_pb_err)?;

    Ok((StatusCode::CREATED, Json(detail.into())))
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(body): Json<UpdatePiggyBankRequest>,
) -> Result<Json<PiggyBankDto>, ApiError> {
    active.ensure_writable()?;
    let return_date = body
        .return_date
        .as_deref()
        .map(|raw| parse_date(raw, "return_date"))
        .transpose()?;
    let iof_exempt_on = match body.iof_exempt_on {
        Some(Some(raw)) => Some(Some(parse_date(&raw, "iof_exempt_on")?)),
        Some(None) => Some(None),
        None => None,
    };

    let detail = update_piggy_bank(
        &state.db,
        active.user_id,
        active.id(),
        id,
        UpdatePiggyBankInput {
            return_date,
            return_price: body.return_price,
            iof_exempt_on,
        },
    )
    .await?
    .map_err(map_pb_err)?;

    Ok(Json(detail.into()))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    active.ensure_writable()?;
    delete_piggy_bank(&state.db, active.user_id, active.id(), id)
        .await?
        .map_err(map_pb_err)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn preview_reconciliation(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(body): Json<PreviewReconciliationRequest>,
) -> Result<Json<ReconciliationPlanDto>, ApiError> {
    let observed_on = parse_date(&body.observed_on, "observed_on")?;
    let installment_date = body
        .installment_date
        .as_deref()
        .map(|raw| parse_date(raw, "installment_date"))
        .transpose()?;

    let plan = preview_piggy_bank_reconciliation(
        &state.db,
        active.user_id,
        active.id(),
        PreviewReconciliationInput {
            return_cash_transaction_id: body.return_cash_transaction_id,
            observed_net_cents: body.observed_net_cents,
            observed_on,
            installment_date,
        },
    )
    .await?;

    Ok(Json(plan.into()))
}

pub async fn apply_reconciliation(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(body): Json<ApplyReconciliationRequest>,
) -> Result<(StatusCode, Json<ReconciliationApplyResponseDto>), ApiError> {
    active.ensure_writable()?;
    let observed_on = parse_date(&body.observed_on, "observed_on")?;
    let installment_date = body
        .installment_date
        .as_deref()
        .map(|raw| parse_date(raw, "installment_date"))
        .transpose()?;

    let outcome = apply_piggy_bank_reconciliation(
        &state.db,
        active.user_id,
        active.id(),
        ApplyReconciliationInput {
            return_cash_transaction_id: body.return_cash_transaction_id,
            observed_net_cents: body.observed_net_cents,
            observed_on,
            installment_date,
            digest: body.digest,
            description: body.description,
        },
    )
    .await?;

    let status_code = match outcome.status {
        ReconciliationApplyStatus::Applied | ReconciliationApplyStatus::Noop => StatusCode::OK,
        ReconciliationApplyStatus::Stale => StatusCode::CONFLICT,
        ReconciliationApplyStatus::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
    };

    Ok((status_code, Json(outcome.into())))
}
