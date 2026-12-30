use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use finance_db::{
    ExchangeItemInput, LineItemError, LineItemInput, LineItemRow, ReplaceLineItemsInput,
    list_line_items_for_tx, replace_line_items_for_tx,
};
use finance_domain::{Cents, ErrorCode, FriendNotificationIntent, LineItemKind};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::routes::exchanges::{ExchangeInputDto, parse_date_with_time};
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
    #[ts(optional)]
    pub friend_notification_intent: Option<FriendNotificationIntent>,
    #[ts(optional)]
    pub price_to_be_returned: Option<Cents>,
    #[ts(optional)]
    pub exchanges: Option<Vec<ExchangeInputDto>>,
    #[ts(optional)]
    pub historical_correction_confirmation: Option<bool>,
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
    pub category_colour: Option<String>,
    pub category_resolved_text_colour: Option<String>,
    pub category_built_in: bool,
    #[ts(type = "number | null")]
    pub entity_id: Option<i64>,
    pub entity_name: Option<String>,
    pub entity_avatar_name: Option<String>,
    #[ts(type = "number | null")]
    pub entity_avatar_attachment_id: Option<i64>,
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
            category_colour: r.category_colour.clone(),
            category_resolved_text_colour: r.resolved_category_text_colour(),
            category_built_in: r.category_built_in.unwrap_or(false),
            entity_id: r.entity_id,
            entity_name: r.entity_name.clone(),
            entity_avatar_name: r.entity_avatar_name.clone(),
            entity_avatar_attachment_id: r.entity_avatar_attachment_id,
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
                LineItemError::FriendNotificationIntentRequired => {
                    "friend_notification_intent_required"
                }
                LineItemError::CardBoundRequiresCreditCard => "card_bound_requires_credit_card",
                LineItemError::ExchangeScheduleMismatch => "exchange_schedule_mismatch",
                LineItemError::PaidProjectionLocked => "paid_history_locked",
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
    let mut items = Vec::with_capacity(payload.items.len());
    for i in payload.items {
        let mut exchanges = Vec::new();
        for ex in i.exchanges.unwrap_or_default() {
            let (date, time) = parse_date_with_time(&ex.date)?;
            exchanges.push(ExchangeItemInput {
                bound_type: ex.bound_type,
                exchange_type: ex.exchange_type,
                price: ex.price,
                date,
                time,
                month: ex.month,
                year: ex.year,
            });
        }
        items.push(LineItemInput {
            description: i.description,
            item_kind: i.item_kind,
            price: i.price,
            comment: i.comment,
            category_id: i.category_id,
            entity_id: i.entity_id,
            friend_notification_intent: i.friend_notification_intent,
            price_to_be_returned: i.price_to_be_returned,
            exchanges,
            historical_correction_confirmation: i
                .historical_correction_confirmation
                .unwrap_or(false),
        });
    }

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
