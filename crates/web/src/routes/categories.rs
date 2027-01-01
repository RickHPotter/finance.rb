use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use finance_db::{
    CategoryDetail, CategoryError, CategoryMergeApplyOutcome, CategoryMergePlan,
    CategoryMergeRowPlan, CreateCategoryFullInput, UpdateCategoryInput, apply_category_merge,
    create_category_detailed, delete_category, find_category_detailed, list_categories_detailed,
    preview_category_merge, update_category,
};
use finance_domain::{
    CategoryMergeApplyStatus, CategoryMergeOutcome, CategoryMergeRowAction, ErrorCode,
    TextColourMode,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateCategoryRequest {
    pub category_name: String,
    #[ts(optional)]
    pub colour: Option<String>,
    #[ts(optional)]
    pub text_colour_mode: Option<TextColourMode>,
    #[ts(optional)]
    pub text_colour: Option<String>,
    #[ts(type = "number | null", optional)]
    pub parent_category_id: Option<i64>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateCategoryRequest {
    #[ts(optional)]
    pub category_name: Option<String>,
    #[ts(optional)]
    pub colour: Option<String>,
    #[ts(optional)]
    pub text_colour_mode: Option<TextColourMode>,
    #[ts(optional)]
    pub text_colour: Option<Option<String>>,
    #[ts(type = "number | null", optional)]
    pub parent_category_id: Option<Option<i64>>,
    #[ts(optional)]
    pub active: Option<bool>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CategoryDto {
    #[ts(type = "number")]
    pub id: i64,
    pub category_name: String,
    pub built_in: bool,
    pub active: bool,
    pub colour: String,
    pub text_colour_mode: String,
    pub text_colour: Option<String>,
    pub resolved_text_colour: String,
    pub colour_contrast_ratio: f64,
    #[ts(type = "number | null")]
    pub parent_category_id: Option<i64>,
    #[ts(type = "number[]")]
    pub subtree_ids: Vec<i64>,
    pub subcategories_count: usize,
    pub rollup_card_transactions_count: i64,
    pub rollup_card_transactions_total: i64,
    pub rollup_cash_transactions_count: i64,
    pub rollup_cash_transactions_total: i64,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CategoryListResponse {
    pub categories: Vec<CategoryDto>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CategoryMergePreviewRequest {
    #[ts(type = "number")]
    pub destination_id: i64,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CategoryMergeApplyRequest {
    #[ts(type = "number")]
    pub destination_id: i64,
    pub digest: String,
    pub confirmed: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CategoryMergeRowDto {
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
pub struct CategoryMergePlanDto {
    #[ts(type = "number")]
    pub source_id: i64,
    #[ts(type = "number")]
    pub destination_id: i64,
    pub outcome: CategoryMergeOutcome,
    pub reason_code: Option<String>,
    pub transfer_count: usize,
    pub collapse_count: usize,
    pub conflict_count: usize,
    pub rows: Vec<CategoryMergeRowDto>,
    pub digest: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CategoryMergeApplyResponseDto {
    pub status: CategoryMergeApplyStatus,
    pub reason_code: Option<String>,
    pub plan: CategoryMergePlanDto,
    pub audit_operation_id: Option<String>,
}

impl From<&CategoryDetail> for CategoryDto {
    fn from(c: &CategoryDetail) -> Self {
        Self {
            id: c.id,
            category_name: c.category_name.clone(),
            built_in: c.built_in,
            active: c.active,
            colour: c.colour.clone(),
            text_colour_mode: c.text_colour_mode.clone(),
            text_colour: c.text_colour.clone(),
            resolved_text_colour: c.resolved_text_colour.clone(),
            colour_contrast_ratio: c.colour_contrast_ratio,
            parent_category_id: c.parent_category_id,
            subtree_ids: c.subtree_ids.clone(),
            subcategories_count: c.subcategories_count,
            rollup_card_transactions_count: c.rollup_card_transactions_count,
            rollup_card_transactions_total: c.rollup_card_transactions_total,
            rollup_cash_transactions_count: c.rollup_cash_transactions_count,
            rollup_cash_transactions_total: c.rollup_cash_transactions_total,
        }
    }
}

impl From<&CategoryMergeRowPlan> for CategoryMergeRowDto {
    fn from(r: &CategoryMergeRowPlan) -> Self {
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

impl From<CategoryMergePlan> for CategoryMergePlanDto {
    fn from(p: CategoryMergePlan) -> Self {
        Self {
            source_id: p.source_id,
            destination_id: p.destination_id,
            outcome: p.outcome,
            reason_code: p.reason_code,
            transfer_count: p.transfer_count,
            collapse_count: p.collapse_count,
            conflict_count: p.conflict_count,
            rows: p.rows.iter().map(CategoryMergeRowDto::from).collect(),
            digest: p.digest,
        }
    }
}

impl From<CategoryMergeApplyOutcome> for CategoryMergeApplyResponseDto {
    fn from(o: CategoryMergeApplyOutcome) -> Self {
        Self {
            status: o.status,
            reason_code: o.reason_code,
            plan: o.plan.into(),
            audit_operation_id: o.audit_operation_id.map(|u| u.to_string()),
        }
    }
}

fn map_category_err(err: CategoryError) -> ApiError {
    match err {
        CategoryError::NotFound => ApiError::not_found("category"),
        CategoryError::ParentNotFound => ApiError::not_found("parent_category"),
        CategoryError::HasTransactions => {
            ApiError::new(StatusCode::CONFLICT, ErrorCode::Conflict, "category_has_transactions")
                .with_detail(err.to_string())
        }
        other => {
            let key = match other {
                CategoryError::InvalidName => "invalid_category_name",
                CategoryError::DuplicateName => "duplicate_category_name",
                CategoryError::InvalidColour => "invalid_colour",
                CategoryError::InsufficientContrast => "insufficient_contrast",
                CategoryError::ManualTextColourRequired => "manual_text_colour_required",
                CategoryError::CannotBeSelf => "cannot_be_self",
                CategoryError::CannotBeChildOfChild => "cannot_be_child_of_child",
                CategoryError::CannotHaveParentWhenHasChildren => {
                    "cannot_have_parent_when_has_children"
                }
                CategoryError::BuiltInCannotHaveParent => "built_in_cannot_have_parent",
                CategoryError::BuiltInCannotBeParent => "built_in_cannot_be_parent",
                CategoryError::ParentInactive => "cannot_be_active_when_parent_inactive",
                CategoryError::BuiltInProtected => "built_in_category_protected",
                CategoryError::HasChildren => "category_has_children",
                CategoryError::NotFound
                | CategoryError::ParentNotFound
                | CategoryError::HasTransactions => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
                .with_detail(other.to_string())
        }
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
) -> Result<Json<CategoryListResponse>, ApiError> {
    let rows = list_categories_detailed(&state.db, active.user_id).await?;
    Ok(Json(CategoryListResponse {
        categories: rows.iter().map(CategoryDto::from).collect(),
    }))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<CategoryDto>, ApiError> {
    let item = find_category_detailed(&state.db, active.user_id, id)
        .await?
        .ok_or_else(|| ApiError::not_found("category"))?;
    Ok(Json(CategoryDto::from(&item)))
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateCategoryRequest>,
) -> Result<(StatusCode, Json<CategoryDto>), ApiError> {
    let created = create_category_detailed(
        &state.db,
        active.user_id,
        CreateCategoryFullInput {
            category_name: payload.category_name,
            colour: payload.colour,
            text_colour_mode: payload.text_colour_mode,
            text_colour: payload.text_colour,
            parent_category_id: payload.parent_category_id,
        },
    )
    .await?
    .map_err(map_category_err)?;

    Ok((StatusCode::CREATED, Json(CategoryDto::from(&created))))
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateCategoryRequest>,
) -> Result<Json<CategoryDto>, ApiError> {
    let updated = update_category(
        &state.db,
        active.user_id,
        id,
        UpdateCategoryInput {
            category_name: payload.category_name,
            colour: payload.colour,
            text_colour_mode: payload.text_colour_mode,
            text_colour: payload.text_colour,
            parent_category_id: payload.parent_category_id,
            active: payload.active,
        },
    )
    .await?
    .map_err(map_category_err)?;

    Ok(Json(CategoryDto::from(&updated)))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    active.ensure_writable()?;
    delete_category(&state.db, active.user_id, active.id(), id)
        .await?
        .map_err(map_category_err)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn merge_preview(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(source_id): Path<i64>,
    Json(payload): Json<CategoryMergePreviewRequest>,
) -> Result<Json<CategoryMergePlanDto>, ApiError> {
    let plan = preview_category_merge(
        &state.db,
        active.user_id,
        active.id(),
        source_id,
        payload.destination_id,
    )
    .await?;
    Ok(Json(plan.into()))
}

pub async fn merge_apply(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(source_id): Path<i64>,
    Json(payload): Json<CategoryMergeApplyRequest>,
) -> Result<(StatusCode, Json<CategoryMergeApplyResponseDto>), ApiError> {
    active.ensure_writable()?;
    let outcome = apply_category_merge(
        &state.db,
        active.user_id,
        active.id(),
        source_id,
        payload.destination_id,
        &payload.digest,
        payload.confirmed,
    )
    .await?;

    let status_code = match outcome.status {
        CategoryMergeApplyStatus::Applied => StatusCode::OK,
        CategoryMergeApplyStatus::Rejected => StatusCode::CONFLICT,
    };

    Ok((status_code, Json(outcome.into())))
}
