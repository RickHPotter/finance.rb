use chrono::{Duration, NaiveDate, NaiveDateTime};
use sqlx::{FromRow, PgPool};
use thiserror::Error;

use crate::pool::DbError;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct PushSubscriptionRow {
    pub id: i64,
    pub user_id: i64,
    pub endpoint: Option<String>,
    pub p256dh: Option<String>,
    pub auth: Option<String>,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct DueInstallmentItem {
    pub installment_id: i64,
    pub cash_transaction_id: i64,
    pub description: String,
    pub price: i32,
    pub due_date: NaiveDateTime,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DuePaymentsSummary {
    pub overdue: Vec<DueInstallmentItem>,
    pub due_today: Vec<DueInstallmentItem>,
    pub due_tomorrow: Vec<DueInstallmentItem>,
}

#[derive(Debug, Error)]
pub enum PushSubscriptionError {
    #[error("{resource} not found")]
    NotFound { resource: &'static str },
    #[error("{code}: {detail}")]
    Validation { code: &'static str, detail: String },
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for PushSubscriptionError {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(DbError::Sqlx(err))
    }
}

pub async fn list_push_subscriptions(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<PushSubscriptionRow>, PushSubscriptionError> {
    let rows = sqlx::query_as::<_, PushSubscriptionRow>(
        "SELECT id, user_id, endpoint, p256dh, auth, created_at \
         FROM subscriptions \
         WHERE user_id = $1 \
         ORDER BY created_at DESC, id DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn upsert_push_subscription(
    pool: &PgPool,
    user_id: i64,
    endpoint: &str,
    p256dh: &str,
    auth: &str,
) -> Result<PushSubscriptionRow, PushSubscriptionError> {
    let endpoint = endpoint.trim();
    let p256dh = p256dh.trim();
    let auth = auth.trim();

    if !(endpoint.starts_with("https://") || endpoint.starts_with("http://"))
        || p256dh.is_empty()
        || auth.is_empty()
    {
        return Err(PushSubscriptionError::Validation {
            code: "invalid_push_subscription",
            detail: "valid push endpoint URL, p256dh, and auth keys are required".to_owned(),
        });
    }

    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM subscriptions WHERE user_id = $1 AND endpoint = $2 LIMIT 1",
    )
    .bind(user_id)
    .bind(endpoint)
    .fetch_optional(pool)
    .await?;

    let row = if let Some(id) = existing {
        sqlx::query_as::<_, PushSubscriptionRow>(
            "UPDATE subscriptions \
             SET p256dh = $2, auth = $3, updated_at = timezone('UTC', now()) \
             WHERE id = $1 \
             RETURNING id, user_id, endpoint, p256dh, auth, created_at",
        )
        .bind(id)
        .bind(p256dh)
        .bind(auth)
        .fetch_one(pool)
        .await?
    } else {
        sqlx::query_as::<_, PushSubscriptionRow>(
            "INSERT INTO subscriptions (user_id, endpoint, p256dh, auth, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, timezone('UTC', now()), timezone('UTC', now())) \
             RETURNING id, user_id, endpoint, p256dh, auth, created_at",
        )
        .bind(user_id)
        .bind(endpoint)
        .bind(p256dh)
        .bind(auth)
        .fetch_one(pool)
        .await?
    };

    Ok(row)
}

pub async fn delete_push_subscription(
    pool: &PgPool,
    user_id: i64,
    subscription_id: i64,
) -> Result<(), PushSubscriptionError> {
    let res = sqlx::query("DELETE FROM subscriptions WHERE id = $1 AND user_id = $2")
        .bind(subscription_id)
        .bind(user_id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(PushSubscriptionError::NotFound {
            resource: "push_subscription",
        });
    }
    Ok(())
}

pub async fn due_payment_items_for_user(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    today: NaiveDate,
) -> Result<DuePaymentsSummary, PushSubscriptionError> {
    let today_start = today.and_hms_opt(0, 0, 0).unwrap_or_default();
    let tomorrow_start = (today + Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .unwrap_or_default();
    let day_after_start = (today + Duration::days(2))
        .and_hms_opt(0, 0, 0)
        .unwrap_or_default();

    let rows = sqlx::query_as::<_, DueInstallmentItem>(
        "SELECT i.id AS installment_id, ct.id AS cash_transaction_id, ct.description, \
                i.price, i.date AS due_date \
         FROM installments i \
         INNER JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         WHERE ct.user_id = $1 AND ct.context_id = $2 \
           AND i.installment_type = 'CashInstallment' \
           AND COALESCE(i.paid, false) = false \
           AND i.date < $3 \
         ORDER BY i.date ASC, i.id ASC",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(day_after_start)
    .fetch_all(pool)
    .await?;

    let mut summary = DuePaymentsSummary::default();
    for item in rows {
        if item.due_date < today_start {
            summary.overdue.push(item);
        } else if item.due_date < tomorrow_start {
            summary.due_today.push(item);
        } else {
            summary.due_tomorrow.push(item);
        }
    }

    Ok(summary)
}
