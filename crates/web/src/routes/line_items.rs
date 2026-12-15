use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use finance_db::{
    LineItemError, LineItemInput, LineItemRow, ReplaceLineItemsInput, list_line_items_for_tx,
    replace_line_items_for_tx,
};
use finance_domain::{Cents, ErrorCode, LineItemKind};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListLineItemsQuery {
    pub transactable_type: String,
    pub transactable_id: i64,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct LineItemInputDto {
    pub description: String,
    pub item_kind: LineItemKind,
    pub price: Cents,
    #[ts(optional)]
    pub comment: Option<String>,
    #[ts(type = "number | null", optional)]
    pub category_id: Option<i64>,
    #[ts(type = "number | null", optional)]
    pub entity_id: Option<i64>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ReplaceLineItemsRequest {
    pub transactable_type: String,
    #[ts(type = "number")]
    pub transactable_id: i64,
    pub items: Vec<LineItemInputDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct LineItemDto {
    #[ts(type = "number")]
    pub id: i64,
    pub transactable_type: String,
    #[ts(type = "number")]
    pub transactable_id: i64,
    pub description: String,
    pub item_kind: String,
    pub price: Cents,
    pub comment: Option<String>,
    pub friend_notification_intent: Option<String>,
    #[ts(type = "number | null")]
    pub category_id: Option<i64>,
    pub category_name: Option<String>,
    #[ts(type = "number | null")]
    pub entity_id: Option<i64>,
    pub entity_name: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct LineItemListResponse {
    pub line_items: Vec<LineItemDto>,
}

impl From<&LineItemRow> for LineItemDto {
    fn from(r: &LineItemRow) -> Self {
        Self {
            id: r.id,
            transactable_type: r.transactable_type.clone(),
            transactable_id: r.transactable_id,
            description: r.description.clone(),
            item_kind: r.item_kind.clone(),
            price: Cents::from(r.price),
            comment: r.comment.clone(),
            friend_notification_intent: r.friend_notification_intent.clone(),
            category_id: r.category_id,
            category_name: r.category_name.clone(),
            entity_id: r.entity_id,
            entity_name: r.entity_name.clone(),
        }
    }
}

fn map_line_item_err(err: LineItemError) -> ApiError {
    match err {
        LineItemError::ParentNotFound => ApiError::not_found("transactable"),
        LineItemError::CategoryNotFound => ApiError::not_found("category"),
        LineItemError::EntityNotFound => ApiError::not_found("entity"),
        other => {
            let key = match other {
                LineItemError::InvalidTransactableType => "invalid_transactable_type",
                LineItemError::EmptyDescription => "empty_line_item_description",
                LineItemError::OnlyOneDiscount => "only_one_discount",
                LineItemError::DiscountExpenseOnly => "discount_expense_only",
                LineItemError::DiscountPriceMustBeNonNegative => "discount_must_be_non_negative",
                LineItemError::DiscountEntityForbidden => "discount_entity_forbidden",
                LineItemError::ProductPriceSignMismatch => "product_price_sign_mismatch",
                LineItemError::LineItemsSumMismatch => "line_items_sum_mismatch",
                LineItemError::MustBeLeafCategory => "must_be_leaf_category",
                LineItemError::DiscountCategoryReserved => "discount_category_reserved",
                LineItemError::DiscountCategoryRequired => "discount_category_required",
                LineItemError::ParentNotFound
                | LineItemError::CategoryNotFound
                | LineItemError::EntityNotFound => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
                .with_detail(other.to_string())
        }
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListLineItemsQuery>,
) -> Result<Json<LineItemListResponse>, ApiError> {
    let rows = list_line_items_for_tx(
        &state.db,
        active.user_id,
        active.id(),
        &query.transactable_type,
        query.transactable_id,
    )
    .await?
    .map_err(map_line_item_err)?;

    Ok(Json(LineItemListResponse {
        line_items: rows.iter().map(LineItemDto::from).collect(),
    }))
}

pub async fn replace(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<ReplaceLineItemsRequest>,
) -> Result<Json<LineItemListResponse>, ApiError> {
    active.ensure_writable()?;
    let items = payload
        .items
        .into_iter()
        .map(|i| LineItemInput {
            description: i.description,
            item_kind: i.item_kind,
            price: i.price,
            comment: i.comment,
            category_id: i.category_id,
            entity_id: i.entity_id,
        })
        .collect();

    let rows = replace_line_items_for_tx(
        &state.db,
        active.user_id,
        active.id(),
        ReplaceLineItemsInput {
            transactable_type: payload.transactable_type,
            transactable_id: payload.transactable_id,
            items,
        },
    )
    .await?
    .map_err(map_line_item_err)?;

    Ok(Json(LineItemListResponse {
        line_items: rows.iter().map(LineItemDto::from).collect(),
    }))
}
