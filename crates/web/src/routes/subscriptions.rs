use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::Datelike;
use finance_db::{
    AttachedTransactionRow, CreateSubscriptionInput, SubscriptionDetail, SubscriptionError,
    SubscriptionFilter, UpdateSubscriptionInput, attach_transactions_to_subscription,
    bulk_update_subscriptions, create_subscription, delete_subscription,
    fetch_allocations_for_tx_ids, find_subscription, list_subscriptions, transition_subscription,
    update_subscription,
};
use finance_domain::{
    Cents, ErrorCode, SubscriptionBulkAction, SubscriptionKind, SubscriptionLifecycleEvent,
    SubscriptionStatus,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::routes::card_transactions::{TxCategoryChipDto, TxEntityChipDto, parse_csv_ids};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListSubscriptionsQuery {
    pub status: Option<String>,
    pub kind: Option<String>,
    pub search: Option<String>,
    pub category_ids: Option<String>,
    pub entity_ids: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateSubscriptionRequest {
    pub description: String,
    #[ts(optional)]
    pub comment: Option<String>,
    #[ts(optional)]
    pub subscription_kind: Option<SubscriptionKind>,
    #[ts(optional)]
    pub status: Option<SubscriptionStatus>,
    #[ts(type = "number | null", optional)]
    pub main_category_id: Option<i64>,
    #[ts(type = "number[]", optional)]
    pub category_ids: Option<Vec<i64>>,
    #[ts(type = "number[]", optional)]
    pub entity_ids: Option<Vec<i64>>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateSubscriptionRequest {
    #[ts(optional)]
    pub description: Option<String>,
    #[ts(optional)]
    pub comment: Option<Option<String>>,
    #[ts(type = "number", optional)]
    pub main_category_id: Option<i64>,
    #[ts(type = "number[]", optional)]
    pub category_ids: Option<Vec<i64>>,
    #[ts(type = "number[]", optional)]
    pub entity_ids: Option<Vec<i64>>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct TransitionSubscriptionRequest {
    pub event: SubscriptionLifecycleEvent,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct AttachTargetDto {
    pub transactable_type: String,
    #[ts(type = "number")]
    pub transactable_id: i64,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct AttachSubscriptionTransactionsRequest {
    pub transactions: Vec<AttachTargetDto>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct BulkUpdateSubscriptionsRequest {
    #[ts(type = "number[]")]
    pub ids: Vec<i64>,
    pub action: SubscriptionBulkAction,
    #[ts(optional)]
    pub value: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SubscriptionDto {
    #[ts(type = "number")]
    pub id: i64,
    pub description: String,
    pub price: Cents,
    pub comment: Option<String>,
    pub status: String,
    pub subscription_kind: String,
    #[ts(type = "number")]
    pub main_category_id: i64,
    pub main_category_name: String,
    pub main_category_colour: String,
    pub main_category_text_colour: String,
    pub cash_transactions_count: i32,
    pub card_transactions_count: i32,
    pub can_be_destroyed: bool,
    #[ts(type = "number[]")]
    pub category_ids: Vec<i64>,
    #[ts(type = "number[]")]
    pub entity_ids: Vec<i64>,
    pub categories: Vec<TxCategoryChipDto>,
    pub entities: Vec<TxEntityChipDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AttachedSubscriptionTxDto {
    pub transactable_type: String,
    #[ts(type = "number")]
    pub transactable_id: i64,
    pub description: String,
    pub date: String,
    pub reference_month_year: String,
    pub price: Cents,
    pub paid: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SubscriptionListResponse {
    pub subscriptions: Vec<SubscriptionDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SubscriptionDetailResponse {
    pub subscription: SubscriptionDto,
    pub attached_transactions: Vec<AttachedSubscriptionTxDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BulkUpdateSubscriptionsResponse {
    pub updated_count: usize,
}

fn sub_dto_with_chips(
    d: &SubscriptionDetail,
    categories: Vec<TxCategoryChipDto>,
    entities: Vec<TxEntityChipDto>,
) -> SubscriptionDto {
    let r = &d.row;
    SubscriptionDto {
        id: r.id,
        description: r.description.clone(),
        price: Cents::from(r.price),
        comment: r.comment.clone(),
        status: r.status.clone(),
        subscription_kind: r.subscription_kind.clone(),
        main_category_id: r.main_category_id,
        main_category_name: r.main_category_name.clone(),
        main_category_colour: r.main_category_colour.clone(),
        main_category_text_colour: r.resolved_main_category_text_colour(),
        cash_transactions_count: r.cash_transactions_count,
        card_transactions_count: r.card_transactions_count,
        can_be_destroyed: r.cash_transactions_count == 0 && r.card_transactions_count == 0,
        category_ids: d.category_ids.clone(),
        entity_ids: d.entity_ids.clone(),
        categories,
        entities,
    }
}

impl From<&SubscriptionDetail> for SubscriptionDto {
    fn from(d: &SubscriptionDetail) -> Self {
        sub_dto_with_chips(d, Vec::new(), Vec::new())
    }
}

impl From<&AttachedTransactionRow> for AttachedSubscriptionTxDto {
    fn from(r: &AttachedTransactionRow) -> Self {
        let ref_year = r.year.unwrap_or_else(|| r.date.year());
        let ref_month = r
            .month
            .unwrap_or_else(|| i32::try_from(r.date.month()).unwrap_or(1));
        Self {
            transactable_type: r.transactable_type.clone(),
            transactable_id: r.transactable_id,
            description: r.description.clone(),
            date: r.date.date().to_string(),
            reference_month_year: format!("{ref_year:04}-{ref_month:02}"),
            price: Cents::from(r.price),
            paid: r.paid.unwrap_or(false),
        }
    }
}

fn map_sub_err(err: SubscriptionError) -> ApiError {
    match err {
        SubscriptionError::NotFound => ApiError::not_found("subscription"),
        SubscriptionError::TransactionNotFound => ApiError::not_found("transaction"),
        SubscriptionError::CannotDestroyWithTransactions => ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::Conflict,
            "cannot_destroy_with_transactions",
        )
        .with_detail(err.to_string()),
        other => {
            let key = match other {
                SubscriptionError::EmptyDescription => "empty_subscription_description",
                SubscriptionError::InvalidMainCategory => "invalid_main_category",
                SubscriptionError::InvalidCategory => "invalid_category",
                SubscriptionError::InvalidEntity => "invalid_entity",
                SubscriptionError::InvalidTransition => "invalid_subscription_transition",
                SubscriptionError::IncomeCashOnly => "income_cash_only",
                SubscriptionError::InvalidBulkSelection => "invalid_bulk_selection",
                SubscriptionError::InvalidBulkValue => "invalid_bulk_value",
                SubscriptionError::NotFound
                | SubscriptionError::TransactionNotFound
                | SubscriptionError::CannotDestroyWithTransactions => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
                .with_detail(other.to_string())
        }
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListSubscriptionsQuery>,
) -> Result<Json<SubscriptionListResponse>, ApiError> {
    let rows = list_subscriptions(
        &state.db,
        active.user_id,
        active.id(),
        &SubscriptionFilter {
            status: query.status.as_deref().and_then(SubscriptionStatus::parse),
            kind: query.kind.as_deref().and_then(SubscriptionKind::parse),
            search: query.search,
            category_ids: query.category_ids.as_deref().map_or_default(parse_csv_ids),
            entity_ids: query.entity_ids.as_deref().map_or_default(parse_csv_ids),
        },
    )
    .await?;

    let sub_ids: Vec<i64> = rows.iter().map(|d| d.row.id).collect();
    let (cats_map, ents_map) =
        fetch_allocations_for_tx_ids(&state.db, "Subscription", &sub_ids).await?;

    let subscriptions = rows
        .iter()
        .map(|d| {
            let cats = cats_map
                .get(&d.row.id)
                .map_or_default(|v| v.iter().map(TxCategoryChipDto::from).collect());
            let ents = ents_map
                .get(&d.row.id)
                .map_or_default(|v| v.iter().map(TxEntityChipDto::from).collect());
            sub_dto_with_chips(d, cats, ents)
        })
        .collect();

    Ok(Json(SubscriptionListResponse { subscriptions }))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<SubscriptionDetailResponse>, ApiError> {
    let (sub, attached) = find_subscription(&state.db, active.user_id, active.id(), id)
        .await?
        .ok_or_else(|| ApiError::not_found("subscription"))?;
    let (cats_map, ents_map) =
        fetch_allocations_for_tx_ids(&state.db, "Subscription", &[sub.row.id]).await?;
    let cats = cats_map
        .get(&sub.row.id)
        .map_or_default(|v| v.iter().map(TxCategoryChipDto::from).collect());
    let ents = ents_map
        .get(&sub.row.id)
        .map_or_default(|v| v.iter().map(TxEntityChipDto::from).collect());

    Ok(Json(SubscriptionDetailResponse {
        subscription: sub_dto_with_chips(&sub, cats, ents),
        attached_transactions: attached
            .iter()
            .map(AttachedSubscriptionTxDto::from)
            .collect(),
    }))
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateSubscriptionRequest>,
) -> Result<(StatusCode, Json<SubscriptionDto>), ApiError> {
    active.ensure_writable()?;
    let detail = create_subscription(
        &state.db,
        active.user_id,
        active.id(),
        CreateSubscriptionInput {
            description: payload.description,
            comment: payload.comment,
            subscription_kind: payload.subscription_kind.unwrap_or(SubscriptionKind::Expense),
            status: payload.status.unwrap_or(SubscriptionStatus::Active),
            main_category_id: payload.main_category_id,
            category_ids: payload.category_ids.unwrap_or_default(),
            entity_ids: payload.entity_ids.unwrap_or_default(),
        },
    )
    .await?
    .map_err(map_sub_err)?;

    Ok((StatusCode::CREATED, Json(SubscriptionDto::from(&detail))))
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateSubscriptionRequest>,
) -> Result<Json<SubscriptionDto>, ApiError> {
    active.ensure_writable()?;
    let detail = update_subscription(
        &state.db,
        active.user_id,
        active.id(),
        id,
        UpdateSubscriptionInput {
            description: payload.description,
            comment: payload.comment,
            main_category_id: payload.main_category_id,
            category_ids: payload.category_ids,
            entity_ids: payload.entity_ids,
        },
    )
    .await?
    .map_err(map_sub_err)?;

    Ok(Json(SubscriptionDto::from(&detail)))
}

pub async fn transition(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<TransitionSubscriptionRequest>,
) -> Result<Json<SubscriptionDto>, ApiError> {
    active.ensure_writable()?;
    let detail = transition_subscription(&state.db, active.user_id, active.id(), id, payload.event)
        .await?
        .map_err(map_sub_err)?;
    Ok(Json(SubscriptionDto::from(&detail)))
}

pub async fn attach(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<AttachSubscriptionTransactionsRequest>,
) -> Result<Json<SubscriptionDto>, ApiError> {
    active.ensure_writable()?;
    let targets: Vec<(String, i64)> = payload
        .transactions
        .into_iter()
        .map(|t| (t.transactable_type, t.transactable_id))
        .collect();
    let detail = attach_transactions_to_subscription(
        &state.db,
        active.user_id,
        active.id(),
        id,
        &targets,
    )
    .await?
    .map_err(map_sub_err)?;
    Ok(Json(SubscriptionDto::from(&detail)))
}

pub async fn bulk_update(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<BulkUpdateSubscriptionsRequest>,
) -> Result<Json<BulkUpdateSubscriptionsResponse>, ApiError> {
    active.ensure_writable()?;
    let updated_count = bulk_update_subscriptions(
        &state.db,
        active.user_id,
        active.id(),
        &payload.ids,
        payload.action,
        payload.value.as_deref(),
    )
    .await?
    .map_err(map_sub_err)?;

    Ok(Json(BulkUpdateSubscriptionsResponse { updated_count }))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    active.ensure_writable()?;
    delete_subscription(&state.db, active.user_id, active.id(), id)
        .await?
        .map_err(map_sub_err)?;
    Ok(StatusCode::NO_CONTENT)
}
