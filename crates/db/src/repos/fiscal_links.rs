use chrono::NaiveDateTime;
use finance_fiscal::AccessKey;
use sqlx::{FromRow, PgPool};
use thiserror::Error;

use crate::pool::DbError;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct FiscalLinkRecord {
    pub id: i64,
    pub user_id: i64,
    pub context_id: i64,
    pub access_key: String,
    pub transactable_type: String,
    pub transactable_id: i64,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Error)]
pub enum FiscalLinkError {
    #[error("{code}: {detail}")]
    Validation { code: &'static str, detail: String },
    #[error("{resource} not found")]
    NotFound { resource: &'static str },
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for FiscalLinkError {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(DbError::Sqlx(err))
    }
}

pub async fn find_duplicate_fiscal_links(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    access_key: &str,
) -> Result<Vec<FiscalLinkRecord>, FiscalLinkError> {
    let key = AccessKey::parse(access_key).map_err(|_| FiscalLinkError::Validation {
        code: "access_key_invalid",
        detail: "invalid 44-digit fiscal access key".to_owned(),
    })?;

    let rows = sqlx::query_as::<_, FiscalLinkRecord>(
        "SELECT id, user_id, context_id, access_key, transactable_type, transactable_id, created_at \
         FROM fiscal_document_links \
         WHERE user_id = $1 AND context_id = $2 AND access_key = $3 \
         ORDER BY created_at DESC, id DESC",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(key.as_str())
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn create_fiscal_document_link(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    access_key: &str,
    transactable_type: &str,
    transactable_id: i64,
) -> Result<FiscalLinkRecord, FiscalLinkError> {
    let key = AccessKey::parse(access_key).map_err(|_| FiscalLinkError::Validation {
        code: "access_key_invalid",
        detail: "invalid 44-digit fiscal access key".to_owned(),
    })?;

    let exists: Option<i64> = match transactable_type {
        "CashTransaction" => {
            sqlx::query_scalar(
                "SELECT id FROM cash_transactions WHERE id = $1 AND user_id = $2 AND context_id = $3",
            )
            .bind(transactable_id)
            .bind(user_id)
            .bind(context_id)
            .fetch_optional(pool)
            .await?
        }
        "CardTransaction" => {
            sqlx::query_scalar(
                "SELECT id FROM card_transactions WHERE id = $1 AND user_id = $2 AND context_id = $3",
            )
            .bind(transactable_id)
            .bind(user_id)
            .bind(context_id)
            .fetch_optional(pool)
            .await?
        }
        other => {
            return Err(FiscalLinkError::Validation {
                code: "unsupported_transactable_type",
                detail: format!("unsupported transactable_type '{other}'"),
            });
        }
    };

    if exists.is_none() {
        return Err(FiscalLinkError::NotFound {
            resource: "transaction",
        });
    }

    let row = sqlx::query_as::<_, FiscalLinkRecord>(
        "INSERT INTO fiscal_document_links \
         (user_id, context_id, access_key, transactable_type, transactable_id, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, timezone('UTC', now()), timezone('UTC', now())) \
         ON CONFLICT (transactable_type, transactable_id) DO UPDATE SET \
           access_key = EXCLUDED.access_key, \
           updated_at = timezone('UTC', now()) \
         RETURNING id, user_id, context_id, access_key, transactable_type, transactable_id, created_at",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(key.as_str())
    .bind(transactable_type)
    .bind(transactable_id)
    .fetch_one(pool)
    .await?;

    Ok(row)
}
