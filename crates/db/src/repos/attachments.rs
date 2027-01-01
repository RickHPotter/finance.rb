use chrono::NaiveDateTime;
use sqlx::{FromRow, PgPool};
use thiserror::Error;

use crate::pool::DbError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentRecordType {
    CashTransaction,
    CardTransaction,
    LineItem,
    FiscalReceiptDraft,
    UserProfile,
    Entity,
}

impl AttachmentRecordType {
    pub fn parse(raw: &str) -> Result<Self, AttachmentError> {
        match raw.trim() {
            "CashTransaction" => Ok(Self::CashTransaction),
            "CardTransaction" => Ok(Self::CardTransaction),
            "LineItem" => Ok(Self::LineItem),
            "FiscalReceiptDraft" => Ok(Self::FiscalReceiptDraft),
            "UserProfile" => Ok(Self::UserProfile),
            "Entity" => Ok(Self::Entity),
            other => Err(AttachmentError::Validation {
                code: "unsupported_attachment_record_type",
                detail: format!("unsupported record_type '{other}'"),
            }),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CashTransaction => "CashTransaction",
            Self::CardTransaction => "CardTransaction",
            Self::LineItem => "LineItem",
            Self::FiscalReceiptDraft => "FiscalReceiptDraft",
            Self::UserProfile => "UserProfile",
            Self::Entity => "Entity",
        }
    }

    #[must_use]
    pub const fn default_attachment_name(self) -> &'static str {
        match self {
            Self::CashTransaction | Self::CardTransaction | Self::LineItem => "receipts",
            Self::FiscalReceiptDraft => "source",
            Self::UserProfile | Self::Entity => "avatar",
        }
    }

    pub fn validate_name(self, raw_name: Option<&str>) -> Result<&'static str, AttachmentError> {
        let name = raw_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.default_attachment_name());

        match (self, name) {
            (Self::CashTransaction | Self::CardTransaction | Self::LineItem, "receipts") => {
                Ok("receipts")
            }
            (Self::FiscalReceiptDraft, "source") => Ok("source"),
            (Self::FiscalReceiptDraft, "evidence_files") => Ok("evidence_files"),
            (Self::UserProfile | Self::Entity, "avatar") => Ok("avatar"),
            _ => Err(AttachmentError::Validation {
                code: "unsupported_attachment_name",
                detail: format!("attachment name '{name}' is not allowed for {}", self.as_str()),
            }),
        }
    }

    #[must_use]
    pub fn max_attachments_per_name(self, name: &str) -> Option<i64> {
        match (self, name) {
            (Self::FiscalReceiptDraft, "source") | (Self::UserProfile | Self::Entity, "avatar") => {
                Some(1)
            }
            (Self::FiscalReceiptDraft, "evidence_files") => Some(3),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct AttachmentRow {
    pub attachment_id: i64,
    pub blob_id: i64,
    pub name: String,
    pub record_type: String,
    pub record_id: i64,
    pub key: String,
    pub filename: String,
    pub content_type: Option<String>,
    pub byte_size: i64,
    pub checksum: Option<String>,
    pub service_name: String,
    pub metadata: Option<String>,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone)]
pub struct CreateAttachmentInput {
    pub record_type: AttachmentRecordType,
    pub record_id: i64,
    pub attachment_name: String,
    pub key: String,
    pub filename: String,
    pub content_type: String,
    pub byte_size: i64,
    pub checksum: String,
    pub service_name: String,
    pub metadata_json: Option<String>,
}

#[derive(Debug, Error)]
pub enum AttachmentError {
    #[error("{resource} not found")]
    NotFound { resource: &'static str },
    #[error("{code}: {detail}")]
    Validation { code: &'static str, detail: String },
    #[error("attachment limit exceeded for {name} (max {limit})")]
    LimitExceeded { name: String, limit: i64 },
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for AttachmentError {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(DbError::Sqlx(err))
    }
}

async fn ensure_record_owned<'e, E>(
    executor: E,
    user_id: i64,
    record_type: AttachmentRecordType,
    record_id: i64,
) -> Result<(), AttachmentError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let exists: Option<i64> = match record_type {
        AttachmentRecordType::CashTransaction => {
            sqlx::query_scalar("SELECT id FROM cash_transactions WHERE id = $1 AND user_id = $2")
                .bind(record_id)
                .bind(user_id)
                .fetch_optional(executor)
                .await?
        }
        AttachmentRecordType::CardTransaction => {
            sqlx::query_scalar("SELECT id FROM card_transactions WHERE id = $1 AND user_id = $2")
                .bind(record_id)
                .bind(user_id)
                .fetch_optional(executor)
                .await?
        }
        AttachmentRecordType::LineItem => {
            sqlx::query_scalar(
                "SELECT li.id \
                 FROM line_items li \
                 WHERE li.id = $1 AND ( \
                   (li.transactable_type = 'CashTransaction' AND EXISTS ( \
                     SELECT 1 FROM cash_transactions ct WHERE ct.id = li.transactable_id AND ct.user_id = $2 \
                   )) OR \
                   (li.transactable_type = 'CardTransaction' AND EXISTS ( \
                     SELECT 1 FROM card_transactions cr WHERE cr.id = li.transactable_id AND cr.user_id = $2 \
                   )) \
                 )",
            )
            .bind(record_id)
            .bind(user_id)
            .fetch_optional(executor)
            .await?
        }
        AttachmentRecordType::FiscalReceiptDraft => {
            sqlx::query_scalar(
                "SELECT id FROM fiscal_receipt_drafts WHERE id = $1 AND user_id = $2",
            )
            .bind(record_id)
            .bind(user_id)
            .fetch_optional(executor)
            .await?
        }
        AttachmentRecordType::UserProfile => {
            sqlx::query_scalar("SELECT id FROM user_profiles WHERE id = $1 AND user_id = $2")
                .bind(record_id)
                .bind(user_id)
                .fetch_optional(executor)
                .await?
        }
        AttachmentRecordType::Entity => {
            sqlx::query_scalar("SELECT id FROM entities WHERE id = $1 AND user_id = $2")
                .bind(record_id)
                .bind(user_id)
                .fetch_optional(executor)
                .await?
        }
    };

    if exists.is_some() {
        Ok(())
    } else {
        Err(AttachmentError::NotFound {
            resource: "attachment_record",
        })
    }
}

const ATTACHMENT_SELECT: &str = "SELECT \
    asa.id AS attachment_id, \
    asa.blob_id, \
    asa.name, \
    asa.record_type, \
    asa.record_id, \
    asb.key, \
    asb.filename, \
    asb.content_type, \
    asb.byte_size, \
    asb.checksum, \
    asb.service_name, \
    asb.metadata, \
    asa.created_at \
    FROM active_storage_attachments asa \
    INNER JOIN active_storage_blobs asb ON asb.id = asa.blob_id";

pub async fn list_attachments_for_record(
    pool: &PgPool,
    user_id: i64,
    record_type: AttachmentRecordType,
    record_id: i64,
) -> Result<Vec<AttachmentRow>, AttachmentError> {
    ensure_record_owned(pool, user_id, record_type, record_id).await?;

    let sql = format!(
        "{ATTACHMENT_SELECT} \
         WHERE asa.record_type = $1 AND asa.record_id = $2 \
         ORDER BY asa.created_at ASC, asa.id ASC"
    );
    let rows = sqlx::query_as::<_, AttachmentRow>(&sql)
        .bind(record_type.as_str())
        .bind(record_id)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

pub async fn create_blob_and_attach(
    pool: &PgPool,
    user_id: i64,
    input: CreateAttachmentInput,
) -> Result<AttachmentRow, AttachmentError> {
    let valid_name = input
        .record_type
        .validate_name(Some(&input.attachment_name))?;
    let mut tx = pool.begin().await?;
    ensure_record_owned(&mut *tx, user_id, input.record_type, input.record_id).await?;

    if let Some(limit) = input.record_type.max_attachments_per_name(valid_name) {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM active_storage_attachments \
             WHERE record_type = $1 AND record_id = $2 AND name = $3",
        )
        .bind(input.record_type.as_str())
        .bind(input.record_id)
        .bind(valid_name)
        .fetch_one(&mut *tx)
        .await?;

        if count >= limit {
            return Err(AttachmentError::LimitExceeded {
                name: valid_name.to_owned(),
                limit,
            });
        }
    }

    let blob_id: i64 = sqlx::query_scalar(
        "INSERT INTO active_storage_blobs \
         (key, filename, content_type, metadata, service_name, byte_size, checksum, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, timezone('UTC', now())) \
         RETURNING id",
    )
    .bind(&input.key)
    .bind(&input.filename)
    .bind(&input.content_type)
    .bind(input.metadata_json.as_deref().unwrap_or("{}"))
    .bind(&input.service_name)
    .bind(input.byte_size)
    .bind(&input.checksum)
    .fetch_one(&mut *tx)
    .await?;

    let (attachment_id, created_at): (i64, NaiveDateTime) = sqlx::query_as(
        "INSERT INTO active_storage_attachments \
         (name, record_type, record_id, blob_id, created_at) \
         VALUES ($1, $2, $3, $4, timezone('UTC', now())) \
         RETURNING id, created_at",
    )
    .bind(valid_name)
    .bind(input.record_type.as_str())
    .bind(input.record_id)
    .bind(blob_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(AttachmentRow {
        attachment_id,
        blob_id,
        name: valid_name.to_owned(),
        record_type: input.record_type.as_str().to_owned(),
        record_id: input.record_id,
        key: input.key,
        filename: input.filename,
        content_type: Some(input.content_type),
        byte_size: input.byte_size,
        checksum: Some(input.checksum),
        service_name: input.service_name,
        metadata: input.metadata_json,
        created_at,
    })
}

pub async fn find_owned_attachment(
    pool: &PgPool,
    user_id: i64,
    attachment_id: i64,
) -> Result<AttachmentRow, AttachmentError> {
    let sql = format!("{ATTACHMENT_SELECT} WHERE asa.id = $1");
    let row = sqlx::query_as::<_, AttachmentRow>(&sql)
        .bind(attachment_id)
        .fetch_optional(pool)
        .await?
        .ok_or(AttachmentError::NotFound {
            resource: "attachment",
        })?;

    let record_type = AttachmentRecordType::parse(&row.record_type)?;
    ensure_record_owned(pool, user_id, record_type, row.record_id).await?;
    Ok(row)
}

/// Finds an attachment the user is authorized to **read/download**: either they
/// own the backing record, or it is the `avatar` attachment of a `UserProfile`
/// belonging to an accepted friend.
pub async fn find_readable_attachment(
    pool: &PgPool,
    user_id: i64,
    attachment_id: i64,
) -> Result<AttachmentRow, AttachmentError> {
    let sql = format!("{ATTACHMENT_SELECT} WHERE asa.id = $1");
    let row = sqlx::query_as::<_, AttachmentRow>(&sql)
        .bind(attachment_id)
        .fetch_optional(pool)
        .await?
        .ok_or(AttachmentError::NotFound {
            resource: "attachment",
        })?;

    let record_type = AttachmentRecordType::parse(&row.record_type)?;
    if ensure_record_owned(pool, user_id, record_type, row.record_id)
        .await
        .is_ok()
    {
        return Ok(row);
    }

    if record_type == AttachmentRecordType::UserProfile && row.name == "avatar" {
        let is_accepted_friend: bool = sqlx::query_scalar(
            "SELECT EXISTS( \
                 SELECT 1 FROM user_profiles up \
                 INNER JOIN friendships f \
                   ON (f.user_id = $1 AND f.friend_id = up.user_id) \
                   OR (f.friend_id = $1 AND f.user_id = up.user_id) \
                 WHERE up.id = $2 AND f.state = 'accepted' \
             )",
        )
        .bind(user_id)
        .bind(row.record_id)
        .fetch_one(pool)
        .await?;

        if is_accepted_friend {
            return Ok(row);
        }
    }

    Err(AttachmentError::NotFound {
        resource: "attachment_record",
    })
}

/// Deletes an owned attachment and, if no other attachment references its blob,
/// removes the `active_storage_blobs` record and returns the orphaned blob `key`
/// so the caller can remove the backing object from disk.
pub async fn delete_owned_attachment(
    pool: &PgPool,
    user_id: i64,
    attachment_id: i64,
) -> Result<Option<String>, AttachmentError> {
    let mut tx = pool.begin().await?;
    let sql = format!("{ATTACHMENT_SELECT} WHERE asa.id = $1 FOR UPDATE OF asa");
    let row = sqlx::query_as::<_, AttachmentRow>(&sql)
        .bind(attachment_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AttachmentError::NotFound {
            resource: "attachment",
        })?;

    let record_type = AttachmentRecordType::parse(&row.record_type)?;
    ensure_record_owned(&mut *tx, user_id, record_type, row.record_id).await?;

    sqlx::query("DELETE FROM active_storage_attachments WHERE id = $1")
        .bind(attachment_id)
        .execute(&mut *tx)
        .await?;

    let remaining: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM active_storage_attachments WHERE blob_id = $1")
            .bind(row.blob_id)
            .fetch_one(&mut *tx)
            .await?;

    let orphaned_key = if remaining == 0 {
        sqlx::query("DELETE FROM active_storage_blobs WHERE id = $1")
            .bind(row.blob_id)
            .execute(&mut *tx)
            .await?;
        Some(row.key)
    } else {
        None
    };

    tx.commit().await?;
    Ok(orphaned_key)
}
