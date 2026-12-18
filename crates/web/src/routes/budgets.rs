use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use finance_db::{
    BudgetError, BudgetIndexFilter, BudgetMatchedTransactionRecord, BudgetWithAllocations,
    BulkBudgetAction, CreateBudgetInput, UpdateBudgetInput, bulk_mutate_budgets, create_budgets,
    delete_budget, fetch_allocations_for_tx_ids, fetch_budget_chips_for_ids,
    fetch_budget_matched_transactions, find_budget, list_budgets_index, update_budget,
};
use finance_domain::{Cents, ErrorCode};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::routes::card_transactions::{
    MonthYearCountDto, TxCategoryChipDto, TxEntityChipDto, parse_csv_ids,
};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListBudgetsQuery {
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub month_years: Option<String>,
    pub all_month_years: Option<bool>,
    pub use_default_period: Option<bool>,
    pub search: Option<String>,
    pub category_ids: Option<String>,
    pub entity_ids: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct MonthYearInput {
    pub year: i32,
    pub month: i32,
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
pub struct BudgetMatchedTransactionDto {
    pub transactable_type: String,
    #[ts(type = "number")]
    pub transactable_id: i64,
    pub description: String,
    pub line_item_description: Option<String>,
    pub comment: Option<String>,
    pub date: String,
    pub installment_number: i32,
    pub installments_count: i32,
    pub source_name: Option<String>,
    pub paid: bool,
    #[ts(type = "number")]
    pub amount_cents: i64,
    pub categories: Vec<TxCategoryChipDto>,
    pub entities: Vec<TxEntityChipDto>,
}

impl From<&BudgetMatchedTransactionRecord> for BudgetMatchedTransactionDto {
    fn from(r: &BudgetMatchedTransactionRecord) -> Self {
        Self {
            transactable_type: r.transactable_type.clone(),
            transactable_id: r.transactable_id,
            description: r.description.clone(),
            line_item_description: r.line_item_description.clone(),
            comment: r.comment.clone(),
            date: finance_domain::to_brasilia(finance_domain::utc_from_naive(r.date))
                .date_naive()
                .to_string(),
            installment_number: r.installment_number,
            installments_count: r.installments_count,
            source_name: r.source_name.clone(),
            paid: r.paid,
            amount_cents: r.amount_cents,
            categories: Vec::new(),
            entities: Vec::new(),
        }
    }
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
    pub categories: Vec<TxCategoryChipDto>,
    pub entities: Vec<TxEntityChipDto>,
    pub matched_transactions: Vec<BudgetMatchedTransactionDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BudgetListResponse {
    pub budgets: Vec<BudgetDto>,
    pub month_year_counts: Vec<MonthYearCountDto>,
    pub available_years: Vec<i32>,
    pub default_month_years: Vec<i32>,
    pub active_month_years: Vec<i32>,
    pub total_filtered_cents: Cents,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct BulkBudgetsRequest {
    #[ts(type = "number[]")]
    pub ids: Vec<i64>,
    pub action: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BulkBudgetsResponse {
    pub affected_count: usize,
}

fn budget_dto_with_chips(
    b: &BudgetWithAllocations,
    categories: Vec<TxCategoryChipDto>,
    entities: Vec<TxEntityChipDto>,
) -> BudgetDto {
    BudgetDto {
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
        categories,
        entities,
        matched_transactions: Vec::new(),
    }
}

impl From<&BudgetWithAllocations> for BudgetDto {
    fn from(b: &BudgetWithAllocations) -> Self {
        budget_dto_with_chips(b, Vec::new(), Vec::new())
    }
}

fn map_budget_error(err: BudgetError) -> ApiError {
    match err {
        BudgetError::CategoryNotOwned => ApiError::not_found("category"),
        BudgetError::EntityNotOwned => ApiError::not_found("entity"),
        BudgetError::DuplicateBudget => {
            ApiError::new(StatusCode::CONFLICT, ErrorCode::Conflict, "duplicate_budget")
        }
        other => {
            let key = match other {
                BudgetError::InvalidMonthYear => "invalid_month_year",
                BudgetError::ValueMustBeNonPositive => "budget_value_must_be_non_positive",
                BudgetError::MissingAllocations => "missing_categories_or_entities",
                BudgetError::InvalidName => "invalid_name",
                BudgetError::DuplicateName => "duplicate_name",
                BudgetError::CategoryNotOwned
                | BudgetError::EntityNotOwned
                | BudgetError::DuplicateBudget => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
        }
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListBudgetsQuery>,
) -> Result<Json<BudgetListResponse>, ApiError> {
    let month_years = query.month_years.as_deref().map_or_default(|s| {
        parse_csv_ids(s)
            .into_iter()
            .filter_map(|v| i32::try_from(v).ok())
            .collect::<Vec<_>>()
    });

    let result = list_budgets_index(
        &state.db,
        active.user_id,
        active.id(),
        &BudgetIndexFilter {
            year: query.year,
            month: query.month,
            month_years,
            all_month_years: query.all_month_years.unwrap_or(false),
            use_default_period: query.use_default_period.unwrap_or(false),
            search: query.search,
            category_ids: query.category_ids.as_deref().map_or_default(parse_csv_ids),
            entity_ids: query.entity_ids.as_deref().map_or_default(parse_csv_ids),
        },
    )
    .await?;

    let budgets = result
        .budgets
        .iter()
        .map(|b| {
            let cats = result
                .categories_by_budget
                .get(&b.budget.id)
                .map_or_default(|v| v.iter().map(TxCategoryChipDto::from).collect());
            let ents = result
                .entities_by_budget
                .get(&b.budget.id)
                .map_or_default(|v| v.iter().map(TxEntityChipDto::from).collect());
            budget_dto_with_chips(b, cats, ents)
        })
        .collect();

    Ok(Json(BudgetListResponse {
        budgets,
        month_year_counts: result
            .month_year_counts
            .into_iter()
            .map(MonthYearCountDto::from)
            .collect(),
        available_years: result.available_years,
        default_month_years: result.default_month_years,
        active_month_years: result.active_month_years,
        total_filtered_cents: result.total_filtered_cents,
    }))
}

pub async fn bulk_update(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<BulkBudgetsRequest>,
) -> Result<Json<BulkBudgetsResponse>, ApiError> {
    active.ensure_writable()?;
    let Some(action) = BulkBudgetAction::parse(&payload.action) else {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_bulk_action",
        ));
    };
    let affected_count = bulk_mutate_budgets(
        &state.db,
        active.user_id,
        active.id(),
        &payload.ids,
        action,
    )
    .await?;
    Ok(Json(BulkBudgetsResponse { affected_count }))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<BudgetDto>, ApiError> {
    let found = find_budget(&state.db, active.user_id, active.id(), id)
        .await?
        .ok_or_else(|| ApiError::not_found("budget"))?;
    let (cats_map, ents_map) = fetch_budget_chips_for_ids(&state.db, &[found.budget.id]).await?;
    let cats = cats_map
        .get(&found.budget.id)
        .map_or_default(|v| v.iter().map(TxCategoryChipDto::from).collect());
    let ents = ents_map
        .get(&found.budget.id)
        .map_or_default(|v| v.iter().map(TxEntityChipDto::from).collect());
    let matched =
        fetch_budget_matched_transactions(&state.db, active.user_id, active.id(), &found).await?;
    let mut dto = budget_dto_with_chips(&found, cats, ents);
    dto.matched_transactions = build_matched_dtos(&state.db, &matched).await?;
    Ok(Json(dto))
}

async fn build_matched_dtos(
    pool: &sqlx::PgPool,
    matched: &[BudgetMatchedTransactionRecord],
) -> Result<Vec<BudgetMatchedTransactionDto>, ApiError> {
    let mut li_ids = Vec::new();
    let mut cash_ids = Vec::new();
    let mut card_ids = Vec::new();
    for m in matched {
        if let Some(li_id) = m.line_item_id {
            li_ids.push(li_id);
        } else if m.transactable_type == "CashTransaction" {
            cash_ids.push(m.transactable_id);
        } else {
            card_ids.push(m.transactable_id);
        }
    }
    let (li_cats, li_ents) = if li_ids.is_empty() {
        Default::default()
    } else {
        fetch_allocations_for_tx_ids(pool, "LineItem", &li_ids).await?
    };
    let (cash_cats, cash_ents) = if cash_ids.is_empty() {
        Default::default()
    } else {
        fetch_allocations_for_tx_ids(pool, "CashTransaction", &cash_ids).await?
    };
    let (card_cats, card_ents) = if card_ids.is_empty() {
        Default::default()
    } else {
        fetch_allocations_for_tx_ids(pool, "CardTransaction", &card_ids).await?
    };

    Ok(matched
        .iter()
        .map(|m| {
            let mut item = BudgetMatchedTransactionDto::from(m);
            let (cats_map, ents_map, key) = if let Some(li_id) = m.line_item_id {
                (&li_cats, &li_ents, li_id)
            } else if m.transactable_type == "CashTransaction" {
                (&cash_cats, &cash_ents, m.transactable_id)
            } else {
                (&card_cats, &card_ents, m.transactable_id)
            };
            if let Some(c) = cats_map.get(&key) {
                item.categories = c.iter().map(TxCategoryChipDto::from).collect();
            }
            if let Some(e) = ents_map.get(&key) {
                item.entities = e.iter().map(TxEntityChipDto::from).collect();
            }
            item
        })
        .collect())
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
            month_year_counts: Vec::new(),
            available_years: Vec::new(),
            default_month_years: Vec::new(),
            active_month_years: Vec::new(),
            total_filtered_cents: Cents::ZERO,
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
