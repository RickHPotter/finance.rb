use axum::Json;
use axum::extract::State;
use finance_db::{
    AllocationApplyInput, AllocationApplyMode, AllocationMutationApplyOutcome,
    AllocationMutationError, AllocationMutationInput, AllocationMutationPreview,
    AllocationOperationKind, AllocationOwnerRef, AllocationOwnerType, AllocationReasonGroup,
    AllocationTargetKind, apply_allocation_mutation, preview_allocation_mutation,
};
use finance_domain::ErrorCode;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct AllocationMutationRequest {
    pub owner_type: String,
    #[ts(type = "number[]")]
    pub owner_ids: Vec<i64>,
    #[ts(type = "number", optional)]
    pub selected_row_count: Option<usize>,
    pub allocation_type: String,
    pub operation: String,
    #[ts(type = "number | null", optional)]
    pub source_id: Option<i64>,
    #[ts(type = "number | null", optional)]
    pub destination_id: Option<i64>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ApplyAllocationMutationRequest {
    pub owner_type: String,
    #[ts(type = "number[]")]
    pub owner_ids: Vec<i64>,
    #[ts(type = "number", optional)]
    pub selected_row_count: Option<usize>,
    pub allocation_type: String,
    pub operation: String,
    #[ts(type = "number | null", optional)]
    pub source_id: Option<i64>,
    #[ts(type = "number | null", optional)]
    pub destination_id: Option<i64>,
    pub mode: String,
    pub digest: String,
    pub confirmed: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AllocationOwnerRefDto {
    #[ts(type = "number")]
    pub id: i64,
    pub description: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AllocationReasonGroupDto {
    #[ts(type = "'eligible' | 'noop' | 'conflict'")]
    pub status: String,
    pub reason_code: String,
    pub count: usize,
    pub owners: Vec<AllocationOwnerRefDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AllocationMutationPreviewDto {
    #[ts(type = "'category' | 'entity'")]
    pub allocation_type: String,
    #[ts(type = "'add' | 'remove' | 'switch'")]
    pub operation: String,
    pub source_label: Option<String>,
    pub destination_label: Option<String>,
    pub selected_row_count: usize,
    pub unique_owner_count: usize,
    pub eligible_count: usize,
    pub affected_count: usize,
    pub noop_count: usize,
    pub conflict_count: usize,
    pub strict_apply_available: bool,
    pub eligible_only_available: bool,
    pub reasons: Vec<AllocationReasonGroupDto>,
    pub digest: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AllocationMutationApplyResponseDto {
    pub applied: bool,
    pub reason_code: String,
    pub affected_count: usize,
    pub audit_operation_id: Option<String>,
    pub preview: AllocationMutationPreviewDto,
}

impl From<&AllocationOwnerRef> for AllocationOwnerRefDto {
    fn from(r: &AllocationOwnerRef) -> Self {
        Self {
            id: r.id,
            description: r.description.clone(),
        }
    }
}

impl From<&AllocationReasonGroup> for AllocationReasonGroupDto {
    fn from(g: &AllocationReasonGroup) -> Self {
        Self {
            status: g.status.as_str().to_owned(),
            reason_code: g.reason_code.clone(),
            count: g.count,
            owners: g.owners.iter().map(AllocationOwnerRefDto::from).collect(),
        }
    }
}

impl From<&AllocationMutationPreview> for AllocationMutationPreviewDto {
    fn from(p: &AllocationMutationPreview) -> Self {
        Self {
            allocation_type: p.allocation_type.as_str().to_owned(),
            operation: p.operation.as_str().to_owned(),
            source_label: p.source_label.clone(),
            destination_label: p.destination_label.clone(),
            selected_row_count: p.selected_row_count,
            unique_owner_count: p.unique_owner_count,
            eligible_count: p.eligible_count,
            affected_count: p.affected_count,
            noop_count: p.noop_count,
            conflict_count: p.conflict_count,
            strict_apply_available: p.strict_apply_available,
            eligible_only_available: p.eligible_only_available,
            reasons: p.reasons.iter().map(AllocationReasonGroupDto::from).collect(),
            digest: p.digest.clone(),
        }
    }
}

impl From<&AllocationMutationApplyOutcome> for AllocationMutationApplyResponseDto {
    fn from(o: &AllocationMutationApplyOutcome) -> Self {
        Self {
            applied: o.applied,
            reason_code: o.reason_code.clone(),
            affected_count: o.affected_count,
            audit_operation_id: o.audit_operation_id.map(|id| id.to_string()),
            preview: AllocationMutationPreviewDto::from(&o.preview),
        }
    }
}

fn parse_owner_type(raw: &str) -> Result<AllocationOwnerType, ApiError> {
    match raw.trim() {
        "CardTransaction" => Ok(AllocationOwnerType::CardTransaction),
        "CashTransaction" => Ok(AllocationOwnerType::CashTransaction),
        "Budget" => Ok(AllocationOwnerType::Budget),
        _ => Err(ApiError::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_owner_type",
        )),
    }
}

fn parse_target_kind(raw: &str) -> Result<AllocationTargetKind, ApiError> {
    match raw.trim() {
        "category" => Ok(AllocationTargetKind::Category),
        "entity" => Ok(AllocationTargetKind::Entity),
        _ => Err(ApiError::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_allocation_type",
        )),
    }
}

fn parse_operation(raw: &str) -> Result<AllocationOperationKind, ApiError> {
    match raw.trim() {
        "add" => Ok(AllocationOperationKind::Add),
        "remove" => Ok(AllocationOperationKind::Remove),
        "switch" => Ok(AllocationOperationKind::Switch),
        _ => Err(ApiError::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_operation",
        )),
    }
}

fn parse_apply_mode(raw: &str) -> Result<AllocationApplyMode, ApiError> {
    match raw.trim() {
        "strict" => Ok(AllocationApplyMode::Strict),
        "eligible_only" => Ok(AllocationApplyMode::EligibleOnly),
        _ => Err(ApiError::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_mode",
        )),
    }
}

fn map_allocation_error(err: &AllocationMutationError) -> ApiError {
    let key = match err {
        AllocationMutationError::EmptySelection => "empty_selection",
        AllocationMutationError::InvalidAction => "invalid_action",
        AllocationMutationError::SelectionNotCurrent => "selection_not_current",
    };
    ApiError::new(
        axum::http::StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        key,
    )
}

pub async fn preview(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(body): Json<AllocationMutationRequest>,
) -> Result<Json<AllocationMutationPreviewDto>, ApiError> {
    let input = AllocationMutationInput {
        owner_type: parse_owner_type(&body.owner_type)?,
        owner_ids: body.owner_ids,
        selected_row_count: body.selected_row_count.unwrap_or(0),
        allocation_type: parse_target_kind(&body.allocation_type)?,
        operation: parse_operation(&body.operation)?,
        source_id: body.source_id,
        destination_id: body.destination_id,
    };

    let result = preview_allocation_mutation(&state.db, active.user_id, active.id(), &input)
        .await?
        .map_err(|e| map_allocation_error(&e))?;

    Ok(Json(AllocationMutationPreviewDto::from(&result)))
}

pub async fn apply(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(body): Json<ApplyAllocationMutationRequest>,
) -> Result<Json<AllocationMutationApplyResponseDto>, ApiError> {
    active.ensure_writable()?;

    let input = AllocationApplyInput {
        mutation: AllocationMutationInput {
            owner_type: parse_owner_type(&body.owner_type)?,
            owner_ids: body.owner_ids,
            selected_row_count: body.selected_row_count.unwrap_or(0),
            allocation_type: parse_target_kind(&body.allocation_type)?,
            operation: parse_operation(&body.operation)?,
            source_id: body.source_id,
            destination_id: body.destination_id,
        },
        mode: parse_apply_mode(&body.mode)?,
        digest: body.digest,
        confirmed: body.confirmed,
    };

    let outcome = apply_allocation_mutation(&state.db, active.user_id, active.id(), &input)
        .await?
        .map_err(|e| map_allocation_error(&e))?;

    if !outcome.applied {
        return Err(ApiError::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            outcome.reason_code,
        ));
    }

    Ok(Json(AllocationMutationApplyResponseDto::from(&outcome)))
}
