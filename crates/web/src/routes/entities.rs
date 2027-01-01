use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use finance_db::{
    BudgetError, EntityDetailRecord, EntityError, EntityMergeApplyOutcome, EntityMergePlan,
    EntityMergeRowPlan, UpdateEntityInput, apply_entity_merge, create_entity_for_user,
    delete_entity, find_entity_detailed, list_entities_detailed, preview_entity_merge,
    update_entity,
};
use finance_domain::{
    CategoryMergeApplyStatus, CategoryMergeOutcome, CategoryMergeRowAction, Cents, ErrorCode,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateEntityRequest {
    pub entity_name: String,
    #[ts(type = "number | null", optional)]
    pub friendship_id: Option<i64>,
    #[ts(optional)]
    pub avatar_name: Option<String>,
    #[ts(optional)]
    pub active: Option<bool>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateEntityRequest {
    #[ts(optional)]
    pub entity_name: Option<String>,
    #[ts(optional)]
    pub active: Option<bool>,
    #[ts(optional)]
    pub avatar_name: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct EntityDto {
    #[ts(type = "number")]
    pub id: i64,
    pub public_id: String,
    pub entity_name: String,
    pub built_in: bool,
    pub active: bool,
    #[ts(type = "number | null")]
    pub friendship_id: Option<i64>,
    pub avatar_name: String,
    #[ts(type = "number | null")]
    pub custom_avatar_attachment_id: Option<i64>,
    #[ts(type = "number | null")]
    pub friend_avatar_attachment_id: Option<i64>,
    #[ts(type = "number | null")]
    pub avatar_attachment_id: Option<i64>,
    pub card_transactions_count: i32,
    pub card_transactions_total: Cents,
    pub cash_transactions_count: i32,
    pub cash_transactions_total: Cents,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct EntityListResponse {
    pub entities: Vec<EntityDto>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct EntityMergePreviewRequest {
    #[ts(type = "number")]
    pub destination_id: i64,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct EntityMergeApplyRequest {
    #[ts(type = "number")]
    pub destination_id: i64,
    pub digest: String,
    pub confirmed: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct EntityMergeRowDto {
    pub join_table: String,
    #[ts(type = "number")]
    pub join_id: i64,
    pub owner_type: String,
    #[ts(type = "number")]
    pub owner_id: i64,
    pub action: CategoryMergeRowAction,
    pub conflict_reason: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct EntityMergePlanDto {
    #[ts(type = "number")]
    pub source_id: i64,
    #[ts(type = "number")]
    pub destination_id: i64,
    pub outcome: CategoryMergeOutcome,
    pub reason_code: Option<String>,
    pub transfer_count: usize,
    pub collapse_count: usize,
    pub conflict_count: usize,
    pub rows: Vec<EntityMergeRowDto>,
    pub digest: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct EntityMergeApplyResponseDto {
    pub status: CategoryMergeApplyStatus,
    pub reason_code: Option<String>,
    pub plan: EntityMergePlanDto,
    pub audit_operation_id: Option<String>,
}

impl From<&EntityDetailRecord> for EntityDto {
    fn from(e: &EntityDetailRecord) -> Self {
        Self {
            id: e.id,
            public_id: e.public_id.to_string(),
            entity_name: e.entity_name.clone(),
            built_in: e.built_in,
            active: e.active,
            friendship_id: e.friendship_id,
            avatar_name: e.avatar_name.clone(),
            custom_avatar_attachment_id: e.custom_avatar_attachment_id,
            friend_avatar_attachment_id: e.friend_avatar_attachment_id,
            avatar_attachment_id: e.resolved_avatar_attachment_id(),
            card_transactions_count: e.card_transactions_count,
            card_transactions_total: Cents::from(e.card_transactions_total),
            cash_transactions_count: e.cash_transactions_count,
            cash_transactions_total: Cents::from(e.cash_transactions_total),
        }
    }
}

impl From<&EntityMergeRowPlan> for EntityMergeRowDto {
    fn from(r: &EntityMergeRowPlan) -> Self {
        Self {
            join_table: r.join_table.clone(),
            join_id: r.join_id,
            owner_type: r.owner_type.clone(),
            owner_id: r.owner_id,
            action: r.action,
            conflict_reason: r.conflict_reason.clone(),
        }
    }
}

impl From<&EntityMergePlan> for EntityMergePlanDto {
    fn from(p: &EntityMergePlan) -> Self {
        Self {
            source_id: p.source_id,
            destination_id: p.destination_id,
            outcome: p.outcome,
            reason_code: p.reason_code.clone(),
            transfer_count: p.transfer_count,
            collapse_count: p.collapse_count,
            conflict_count: p.conflict_count,
            rows: p.rows.iter().map(EntityMergeRowDto::from).collect(),
            digest: p.digest.clone(),
        }
    }
}

impl From<&EntityMergeApplyOutcome> for EntityMergeApplyResponseDto {
    fn from(o: &EntityMergeApplyOutcome) -> Self {
        Self {
            status: o.status,
            reason_code: o.reason_code.clone(),
            plan: EntityMergePlanDto::from(&o.plan),
            audit_operation_id: o.audit_operation_id.map(|u| u.to_string()),
        }
    }
}

fn map_entity_error(err: EntityError) -> ApiError {
    match err {
        EntityError::NotFound => ApiError::not_found("entity"),
        EntityError::DuplicateName => {
            ApiError::new(StatusCode::CONFLICT, ErrorCode::Conflict, "duplicate_name")
        }
        EntityError::HasDependencies => ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::Conflict,
            "entity_has_transactions",
        ),
        EntityError::InvalidName => {
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, "invalid_name")
        }
        EntityError::BuiltInProtected => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "built_in_protected",
        ),
        EntityError::FriendshipProtected => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "friendship_protected",
        ),
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
) -> Result<Json<EntityListResponse>, ApiError> {
    let rows = list_entities_detailed(&state.db, active.user_id).await?;
    Ok(Json(EntityListResponse {
        entities: rows.iter().map(EntityDto::from).collect(),
    }))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<EntityDto>, ApiError> {
    let row = find_entity_detailed(&state.db, active.user_id, id)
        .await?
        .ok_or_else(|| ApiError::not_found("entity"))?;
    Ok(Json(EntityDto::from(&row)))
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateEntityRequest>,
) -> Result<(StatusCode, Json<EntityDto>), ApiError> {
    let created = create_entity_for_user(
        &state.db,
        active.user_id,
        &payload.entity_name,
        payload.friendship_id,
        payload.avatar_name.as_deref(),
        payload.active,
    )
    .await?
    .map_err(|err| match err {
        BudgetError::DuplicateName => {
            ApiError::new(StatusCode::CONFLICT, ErrorCode::Conflict, "duplicate_name")
        }
        BudgetError::EntityNotOwned => ApiError::not_found("friendship"),
        _ => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_name",
        ),
    })?;

    let detail = find_entity_detailed(&state.db, active.user_id, created.id)
        .await?
        .ok_or_else(|| ApiError::not_found("entity"))?;

    Ok((StatusCode::CREATED, Json(EntityDto::from(&detail))))
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateEntityRequest>,
) -> Result<Json<EntityDto>, ApiError> {
    let updated = update_entity(
        &state.db,
        active.user_id,
        id,
        UpdateEntityInput {
            entity_name: payload.entity_name,
            active: payload.active,
            avatar_name: payload.avatar_name,
        },
    )
    .await?
    .map_err(map_entity_error)?;

    Ok(Json(EntityDto::from(&updated)))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    delete_entity(&state.db, active.user_id, id)
        .await?
        .map_err(map_entity_error)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn merge_preview(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<EntityMergePreviewRequest>,
) -> Result<Json<EntityMergePlanDto>, ApiError> {
    let plan = preview_entity_merge(&state.db, active.user_id, id, payload.destination_id).await?;
    Ok(Json(EntityMergePlanDto::from(&plan)))
}

pub async fn merge_apply(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<EntityMergeApplyRequest>,
) -> Result<Json<EntityMergeApplyResponseDto>, ApiError> {
    active.ensure_writable()?;
    let outcome = apply_entity_merge(
        &state.db,
        active.user_id,
        active.id(),
        id,
        payload.destination_id,
        &payload.digest,
        payload.confirmed,
    )
    .await?;

    Ok(Json(EntityMergeApplyResponseDto::from(&outcome)))
}
