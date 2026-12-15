use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use finance_db::{
    BudgetError, BudgetWithAllocations, CategoryRecord, CreateBudgetInput, EntityRecord,
    UpdateBudgetInput, create_budgets, create_category_for_user, create_entity_for_user,
    delete_budget, find_budget, list_budgets, list_categories_for_user, list_entities_for_user,
    update_budget,
};
use finance_domain::{Cents, ErrorCode};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListBudgetsQuery {
    pub year: Option<i32>,
    pub month: Option<i32>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct MonthYearInput {
    pub year: i32,
    pub month: i32,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateCategoryRequest {
    pub category_name: String,
    #[ts(optional)]
    pub colour: Option<String>,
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
    #[ts(type = "number | null")]
    pub parent_category_id: Option<i64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CategoryListResponse {
    pub categories: Vec<CategoryDto>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateEntityRequest {
    pub entity_name: String,
    #[ts(type = "number | null", optional)]
    pub friendship_id: Option<i64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct EntityDto {
    #[ts(type = "number")]
    pub id: i64,
    pub entity_name: String,
    pub built_in: bool,
    pub active: bool,
    #[ts(type = "number | null")]
    pub friendship_id: Option<i64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct EntityListResponse {
    pub entities: Vec<EntityDto>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateBudgetRequest {
    pub year: i32,
    pub month: i32,
    #[ts(optional)]
    pub month_years: Option<Vec<MonthYearInput>>,
    pub value: Cents,
    #[ts(optional)]
    pub inclusive: Option<bool>,
    #[ts(optional)]
    pub first_installment_only: Option<bool>,
    #[ts(type = "number[]", optional)]
    pub category_ids: Option<Vec<i64>>,
    #[ts(type = "number[]", optional)]
    pub entity_ids: Option<Vec<i64>>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateBudgetRequest {
    #[ts(optional)]
    pub year: Option<i32>,
    #[ts(optional)]
    pub month: Option<i32>,
    #[ts(optional)]
    pub value: Option<Cents>,
    #[ts(optional)]
    pub inclusive: Option<bool>,
    #[ts(optional)]
    pub first_installment_only: Option<bool>,
    #[ts(optional)]
    pub active: Option<bool>,
    #[ts(type = "number[]", optional)]
    pub category_ids: Option<Vec<i64>>,
    #[ts(type = "number[]", optional)]
    pub entity_ids: Option<Vec<i64>>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BudgetDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub context_id: i64,
    pub description: String,
    pub month: i32,
    pub year: i32,
    pub value: Cents,
    pub starting_value: Cents,
    pub remaining_value: Cents,
    pub balance: Option<Cents>,
    pub inclusive: bool,
    pub first_installment_only: bool,
    pub active: bool,
    #[ts(type = "number[]")]
    pub category_ids: Vec<i64>,
    #[ts(type = "number[]")]
    pub entity_ids: Vec<i64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BudgetListResponse {
    pub budgets: Vec<BudgetDto>,
}

impl From<&CategoryRecord> for CategoryDto {
    fn from(c: &CategoryRecord) -> Self {
        Self {
            id: c.id,
            category_name: c.category_name.clone(),
            built_in: c.built_in,
            active: c.active,
            colour: c.colour.clone(),
            parent_category_id: c.parent_category_id,
        }
    }
}

impl From<&EntityRecord> for EntityDto {
    fn from(e: &EntityRecord) -> Self {
        Self {
            id: e.id,
            entity_name: e.entity_name.clone(),
            built_in: e.built_in,
            active: e.active,
            friendship_id: e.friendship_id,
        }
    }
}

impl From<&BudgetWithAllocations> for BudgetDto {
    fn from(b: &BudgetWithAllocations) -> Self {
        Self {
            id: b.budget.id,
            context_id: b.budget.context_id,
            description: b.budget.description.clone(),
            month: b.budget.month,
            year: b.budget.year,
            value: Cents::from(b.budget.value),
            starting_value: Cents::from(b.budget.starting_value),
            remaining_value: Cents::from(b.budget.remaining_value),
            balance: b.budget.balance.map(Cents::from),
            inclusive: b.budget.inclusive,
            first_installment_only: b.budget.first_installment_only,
            active: b.budget.active,
            category_ids: b.category_ids.clone(),
            entity_ids: b.entity_ids.clone(),
        }
    }
}

fn map_budget_error(err: BudgetError) -> ApiError {
    match err {
        BudgetError::CategoryNotOwned => ApiError::not_found("category"),
        BudgetError::EntityNotOwned => ApiError::not_found("entity"),
        BudgetError::DuplicateBudget => {
            ApiError::new(StatusCode::CONFLICT, ErrorCode::Conflict, "duplicate_budget")
        }
        BudgetError::DuplicateName => {
            ApiError::new(StatusCode::CONFLICT, ErrorCode::Conflict, "duplicate_name")
        }
        other => {
            let key = match other {
                BudgetError::InvalidMonthYear => "invalid_month_year",
                BudgetError::ValueMustBeNonPositive => "budget_value_must_be_non_positive",
                BudgetError::MissingAllocations => "missing_categories_or_entities",
                BudgetError::InvalidName => "invalid_name",
                BudgetError::CategoryNotOwned
                | BudgetError::EntityNotOwned
                | BudgetError::DuplicateBudget
                | BudgetError::DuplicateName => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
        }
    }
}

pub async fn categories_index(
    State(state): State<AppState>,
    active: ActiveContext,
) -> Result<Json<CategoryListResponse>, ApiError> {
    let rows = list_categories_for_user(&state.db, active.user_id).await?;
    Ok(Json(CategoryListResponse {
        categories: rows.iter().map(CategoryDto::from).collect(),
    }))
}

pub async fn categories_create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateCategoryRequest>,
) -> Result<(StatusCode, Json<CategoryDto>), ApiError> {
    let created = create_category_for_user(
        &state.db,
        active.user_id,
        &payload.category_name,
        payload.colour.as_deref(),
    )
    .await?
    .map_err(map_budget_error)?;
    Ok((StatusCode::CREATED, Json(CategoryDto::from(&created))))
}

pub async fn entities_index(
    State(state): State<AppState>,
    active: ActiveContext,
) -> Result<Json<EntityListResponse>, ApiError> {
    let rows = list_entities_for_user(&state.db, active.user_id).await?;
    Ok(Json(EntityListResponse {
        entities: rows.iter().map(EntityDto::from).collect(),
    }))
}

pub async fn entities_create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateEntityRequest>,
) -> Result<(StatusCode, Json<EntityDto>), ApiError> {
    let created = create_entity_for_user(
        &state.db,
        active.user_id,
        &payload.entity_name,
        payload.friendship_id,
    )
    .await?
    .map_err(map_budget_error)?;
    Ok((StatusCode::CREATED, Json(EntityDto::from(&created))))
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListBudgetsQuery>,
) -> Result<Json<BudgetListResponse>, ApiError> {
    let rows = list_budgets(
        &state.db,
        active.user_id,
        active.id(),
        query.year,
        query.month,
    )
    .await?;
    Ok(Json(BudgetListResponse {
        budgets: rows.iter().map(BudgetDto::from).collect(),
    }))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<BudgetDto>, ApiError> {
    let found = find_budget(&state.db, active.user_id, active.id(), id)
        .await?
        .ok_or_else(|| ApiError::not_found("budget"))?;
    Ok(Json(BudgetDto::from(&found)))
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateBudgetRequest>,
) -> Result<(StatusCode, Json<BudgetListResponse>), ApiError> {
    active.ensure_writable()?;
    let month_years = payload
        .month_years
        .unwrap_or_default()
        .into_iter()
        .map(|m| (m.year, m.month))
        .collect();

    let created = create_budgets(
        &state.db,
        active.user_id,
        active.id(),
        CreateBudgetInput {
            year: payload.year,
            month: payload.month,
            month_years,
            value: payload.value,
            inclusive: payload.inclusive.unwrap_or(false),
            first_installment_only: payload.first_installment_only.unwrap_or(false),
            category_ids: payload.category_ids.unwrap_or_default(),
            entity_ids: payload.entity_ids.unwrap_or_default(),
        },
    )
    .await?
    .map_err(map_budget_error)?;

    Ok((
        StatusCode::CREATED,
        Json(BudgetListResponse {
            budgets: created.iter().map(BudgetDto::from).collect(),
        }),
    ))
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateBudgetRequest>,
) -> Result<Json<BudgetDto>, ApiError> {
    active.ensure_writable()?;
    let updated = update_budget(
        &state.db,
        active.user_id,
        active.id(),
        id,
        UpdateBudgetInput {
            year: payload.year,
            month: payload.month,
            value: payload.value,
            inclusive: payload.inclusive,
            first_installment_only: payload.first_installment_only,
            active: payload.active,
            category_ids: payload.category_ids,
            entity_ids: payload.entity_ids,
        },
    )
    .await?
    .ok_or_else(|| ApiError::not_found("budget"))?
    .map_err(map_budget_error)?;

    Ok(Json(BudgetDto::from(&updated)))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    active.ensure_writable()?;
    let deleted = delete_budget(&state.db, active.user_id, active.id(), id).await?;
    if !deleted {
        return Err(ApiError::not_found("budget"));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_budget_errors_cleanly() {
        assert_eq!(
            map_budget_error(BudgetError::ValueMustBeNonPositive).error_key,
            "budget_value_must_be_non_positive"
        );
        assert_eq!(
            map_budget_error(BudgetError::DuplicateBudget).status,
            StatusCode::CONFLICT
        );
    }
}
