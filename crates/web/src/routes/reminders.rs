use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::Utc;
use finance_db::{
    DueInstallmentItem, PushSubscriptionError, PushSubscriptionRow, delete_push_subscription,
    due_payment_items_for_user, list_push_subscriptions, upsert_push_subscription,
};
use finance_domain::ErrorCode;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::auth::BearerAuth;
use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct PushSubscriptionDto {
    #[ts(type = "number")]
    pub id: i64,
    pub endpoint: Option<String>,
    pub p256dh: Option<String>,
    pub auth: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct PushSubscriptionListResponse {
    pub subscriptions: Vec<PushSubscriptionDto>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpsertPushSubscriptionRequest {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct DuePaymentItemDto {
    #[ts(type = "number")]
    pub installment_id: i64,
    #[ts(type = "number")]
    pub cash_transaction_id: i64,
    pub description: String,
    pub price: i32,
    pub due_date: String,
    pub bucket: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct DuePaymentsResponse {
    #[ts(type = "number")]
    pub overdue_count: usize,
    #[ts(type = "number")]
    pub due_today_count: usize,
    #[ts(type = "number")]
    pub due_tomorrow_count: usize,
    pub items: Vec<DuePaymentItemDto>,
}

impl From<PushSubscriptionRow> for PushSubscriptionDto {
    fn from(row: PushSubscriptionRow) -> Self {
        Self {
            id: row.id,
            endpoint: row.endpoint,
            p256dh: row.p256dh,
            auth: row.auth,
            created_at: row.created_at.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string(),
        }
    }
}

fn map_due_item(item: DueInstallmentItem, bucket: &str) -> DuePaymentItemDto {
    DuePaymentItemDto {
        installment_id: item.installment_id,
        cash_transaction_id: item.cash_transaction_id,
        description: item.description,
        price: item.price,
        due_date: item.due_date.date().format("%Y-%m-%d").to_string(),
        bucket: bucket.to_owned(),
    }
}

fn map_push_err(err: PushSubscriptionError) -> ApiError {
    match err {
        PushSubscriptionError::NotFound { resource } => ApiError::not_found(resource),
        PushSubscriptionError::Validation { code, detail } => {
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, code)
                .with_detail(detail)
        }
        PushSubscriptionError::Db(db) => ApiError::from(db),
    }
}

pub async fn push_index(
    auth: BearerAuth,
    State(state): State<AppState>,
) -> Result<Json<PushSubscriptionListResponse>, ApiError> {
    let rows = list_push_subscriptions(&state.db, auth.user_id)
        .await
        .map_err(map_push_err)?;
    Ok(Json(PushSubscriptionListResponse {
        subscriptions: rows.into_iter().map(PushSubscriptionDto::from).collect(),
    }))
}

pub async fn push_upsert(
    auth: BearerAuth,
    State(state): State<AppState>,
    Json(req): Json<UpsertPushSubscriptionRequest>,
) -> Result<(StatusCode, Json<PushSubscriptionDto>), ApiError> {
    let row = upsert_push_subscription(&state.db, auth.user_id, &req.endpoint, &req.p256dh, &req.auth)
        .await
        .map_err(map_push_err)?;
    Ok((StatusCode::CREATED, Json(PushSubscriptionDto::from(row))))
}

pub async fn push_destroy(
    auth: BearerAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    delete_push_subscription(&state.db, auth.user_id, id)
        .await
        .map_err(map_push_err)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn due_payments(
    ActiveContext { user_id, context }: ActiveContext,
    State(state): State<AppState>,
) -> Result<Json<DuePaymentsResponse>, ApiError> {
    let today = Utc::now().date_naive();
    let summary = due_payment_items_for_user(&state.db, user_id, context.id, today)
        .await
        .map_err(map_push_err)?;

    let overdue_count = summary.overdue.len();
    let due_today_count = summary.due_today.len();
    let due_tomorrow_count = summary.due_tomorrow.len();

    let mut items = Vec::with_capacity(overdue_count + due_today_count + due_tomorrow_count);
    items.extend(
        summary
            .overdue
            .into_iter()
            .map(|i| map_due_item(i, "overdue")),
    );
    items.extend(
        summary
            .due_today
            .into_iter()
            .map(|i| map_due_item(i, "due_today")),
    );
    items.extend(
        summary
            .due_tomorrow
            .into_iter()
            .map(|i| map_due_item(i, "due_tomorrow")),
    );

    Ok(Json(DuePaymentsResponse {
        overdue_count,
        due_today_count,
        due_tomorrow_count,
        items,
    }))
}
