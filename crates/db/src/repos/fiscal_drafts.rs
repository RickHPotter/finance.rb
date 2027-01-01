use chrono::{NaiveDate, NaiveDateTime};
use finance_domain::{Cents, LineItemKind};
use finance_fiscal::verify_identity_token;
use sqlx::{FromRow, PgPool};
use thiserror::Error;

use crate::pool::DbError;
use crate::repos::card_transactions::{CreateCardTransactionInput, create_card_transaction};
use crate::repos::cash_transactions::{CreateCashTransactionInput, create_cash_transaction};
use crate::repos::fiscal_links::{FiscalLinkError, create_fiscal_document_link};
use crate::repos::line_items::{
    LineItemInput, ReplaceLineItemsInput, replace_line_items_for_tx,
};

pub const MAX_DRAFT_PAYLOAD_BYTES: usize = 256 * 1024;
pub const MAX_DRAFT_ITEMS: usize = 500;

#[derive(Debug, Clone, FromRow)]
pub struct FiscalDraftRow {
    pub id: i64,
    pub user_id: i64,
    pub payload: serde_json::Value,
    pub status: String,
    pub ocr_error: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone)]
pub struct ConvertDraftInput {
    pub draft_id: i64,
    pub category_id: i64,
    pub description_override: Option<String>,
    pub date: NaiveDate,
    pub paid: Option<bool>,
    pub installments_count: u32,
    pub user_card_id: Option<i64>,
    pub entity_id: Option<i64>,
    pub attach_line_items: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertedTransactionOutcome {
    pub transactable_type: String,
    pub transactable_id: i64,
    pub linked_access_key: Option<String>,
    pub line_items_count: usize,
}

#[derive(Debug, Error)]
pub enum FiscalDraftError {
    #[error("{resource} not found")]
    NotFound { resource: &'static str },
    #[error("duplicate verified fiscal draft #{existing_id}")]
    DuplicateDraft { existing_id: i64 },
    #[error("{code}: {detail}")]
    Validation { code: &'static str, detail: String },
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for FiscalDraftError {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(DbError::Sqlx(err))
    }
}

pub fn validate_ready_payload(payload: &serde_json::Value) -> Result<(), FiscalDraftError> {
    let Some(obj) = payload.as_object() else {
        return Err(FiscalDraftError::Validation {
            code: "invalid_draft_payload",
            detail: "payload must be a JSON object".to_owned(),
        });
    };
    if obj.is_empty() {
        return Err(FiscalDraftError::Validation {
            code: "invalid_draft_payload",
            detail: "payload cannot be empty".to_owned(),
        });
    }
    let serialized = serde_json::to_vec(payload).map_err(|_| FiscalDraftError::Validation {
        code: "invalid_draft_payload",
        detail: "unserializable payload".to_owned(),
    })?;
    if serialized.len() > MAX_DRAFT_PAYLOAD_BYTES {
        return Err(FiscalDraftError::Validation {
            code: "payload_too_long",
            detail: "draft payload exceeds 256 KiB".to_owned(),
        });
    }

    let is_ocr = obj
        .get("source")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|s| s == "ocr");

    let total_valid = match obj.get("total_cents") {
        Some(v) if v.is_i64() => {
            let cents = v.as_i64().unwrap_or(0);
            if is_ocr { cents >= 0 } else { cents > 0 }
        }
        Some(v) if v.is_null() && is_ocr => true,
        None if is_ocr => true,
        _ => false,
    };
    if !total_valid {
        return Err(FiscalDraftError::Validation {
            code: "invalid_draft_payload",
            detail: "total_cents is invalid".to_owned(),
        });
    }

    for key in ["discount_cents", "freight_cents"] {
        if let Some(val) = obj.get(key)
            && !val.is_null()
            && val.as_i64().is_none_or(|v| v < 0)
        {
            return Err(FiscalDraftError::Validation {
                code: "invalid_draft_payload",
                detail: format!("{key} must be non-negative"),
            });
        }
    }

    let Some(items) = obj.get("items").and_then(serde_json::Value::as_array) else {
        return Err(FiscalDraftError::Validation {
            code: "invalid_draft_payload",
            detail: "items must be an array".to_owned(),
        });
    };
    if items.len() > MAX_DRAFT_ITEMS || (items.is_empty() && !is_ocr) {
        return Err(FiscalDraftError::Validation {
            code: "invalid_draft_payload",
            detail: "items count is out of bounds".to_owned(),
        });
    }
    for item in items {
        let valid_desc = item
            .get("description")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        let valid_price = item
            .get("price_cents")
            .and_then(serde_json::Value::as_i64)
            .is_some_and(|p| p >= 0);
        if !valid_desc || !valid_price {
            return Err(FiscalDraftError::Validation {
                code: "invalid_draft_payload",
                detail: "each item must have non-empty description and non-negative price_cents"
                    .to_owned(),
            });
        }
    }
    Ok(())
}

pub async fn list_fiscal_drafts(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<FiscalDraftRow>, FiscalDraftError> {
    let rows = sqlx::query_as::<_, FiscalDraftRow>(
        "SELECT id, user_id, payload, status, ocr_error, created_at, updated_at \
         FROM fiscal_receipt_drafts \
         WHERE user_id = $1 \
         ORDER BY created_at DESC, id DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn find_fiscal_draft(
    pool: &PgPool,
    user_id: i64,
    draft_id: i64,
) -> Result<FiscalDraftRow, FiscalDraftError> {
    sqlx::query_as::<_, FiscalDraftRow>(
        "SELECT id, user_id, payload, status, ocr_error, created_at, updated_at \
         FROM fiscal_receipt_drafts \
         WHERE id = $1 AND user_id = $2",
    )
    .bind(draft_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or(FiscalDraftError::NotFound {
        resource: "fiscal_receipt_draft",
    })
}

pub async fn create_ready_fiscal_draft(
    pool: &PgPool,
    user_id: i64,
    jwt_secret: &str,
    payload: serde_json::Value,
    duplicate_confirmed: bool,
) -> Result<FiscalDraftRow, FiscalDraftError> {
    validate_ready_payload(&payload)?;

    let is_ocr = payload
        .get("source")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|s| s == "ocr");
    let access_key = payload
        .get("access_key")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(key) = access_key {
        let token = payload
            .get("identity_token")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let verified = verify_identity_token(jwt_secret, token, user_id).map_err(|_| {
            FiscalDraftError::Validation {
                code: "invalid_identity",
                detail: "identity_token does not match user or access_key".to_owned(),
            }
        })?;
        if verified.as_str() != key {
            return Err(FiscalDraftError::Validation {
                code: "invalid_identity",
                detail: "identity_token access_key mismatch".to_owned(),
            });
        }
    } else if !is_ocr {
        return Err(FiscalDraftError::Validation {
            code: "invalid_identity",
            detail: "non-OCR fiscal draft requires access_key and identity_token".to_owned(),
        });
    }

    let mut tx = pool.begin().await?;
    sqlx::query("SELECT id FROM users WHERE id = $1 FOR UPDATE")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;

    if let Some(key) = access_key
        && !duplicate_confirmed
    {
        let existing_rows = sqlx::query_as::<_, FiscalDraftRow>(
            "SELECT id, user_id, payload, status, ocr_error, created_at, updated_at \
             FROM fiscal_receipt_drafts \
             WHERE user_id = $1 AND payload ->> 'access_key' = $2 \
             ORDER BY id ASC",
        )
        .bind(user_id)
        .bind(key)
        .fetch_all(&mut *tx)
        .await?;

        for row in existing_rows {
            let tok = row
                .payload
                .get("identity_token")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            if verify_identity_token(jwt_secret, tok, user_id)
                .is_ok_and(|k| k.as_str() == key)
            {
                return Err(FiscalDraftError::DuplicateDraft {
                    existing_id: row.id,
                });
            }
        }
    }

    let inserted = sqlx::query_as::<_, FiscalDraftRow>(
        "INSERT INTO fiscal_receipt_drafts (user_id, payload, status, created_at, updated_at) \
         VALUES ($1, $2, 'ready', timezone('UTC', now()), timezone('UTC', now())) \
         RETURNING id, user_id, payload, status, ocr_error, created_at, updated_at",
    )
    .bind(user_id)
    .bind(payload)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(inserted)
}

pub async fn create_ocr_draft_with_status(
    pool: &PgPool,
    user_id: i64,
    status: &str,
    payload: serde_json::Value,
    ocr_error: Option<&str>,
) -> Result<FiscalDraftRow, FiscalDraftError> {
    let row = sqlx::query_as::<_, FiscalDraftRow>(
        "INSERT INTO fiscal_receipt_drafts (user_id, payload, status, ocr_error, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, timezone('UTC', now()), timezone('UTC', now())) \
         RETURNING id, user_id, payload, status, ocr_error, created_at, updated_at",
    )
    .bind(user_id)
    .bind(payload)
    .bind(status)
    .bind(ocr_error)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

pub async fn update_ocr_draft_outcome(
    pool: &PgPool,
    user_id: i64,
    draft_id: i64,
    status: &str,
    payload: serde_json::Value,
    ocr_error: Option<&str>,
) -> Result<FiscalDraftRow, FiscalDraftError> {
    sqlx::query_as::<_, FiscalDraftRow>(
        "UPDATE fiscal_receipt_drafts \
         SET status = $3, payload = $4, ocr_error = $5, updated_at = timezone('UTC', now()) \
         WHERE id = $1 AND user_id = $2 \
         RETURNING id, user_id, payload, status, ocr_error, created_at, updated_at",
    )
    .bind(draft_id)
    .bind(user_id)
    .bind(status)
    .bind(payload)
    .bind(ocr_error)
    .fetch_optional(pool)
    .await?
    .ok_or(FiscalDraftError::NotFound {
        resource: "fiscal_receipt_draft",
    })
}

pub async fn delete_fiscal_draft(
    pool: &PgPool,
    user_id: i64,
    draft_id: i64,
) -> Result<(), FiscalDraftError> {
    let res = sqlx::query("DELETE FROM fiscal_receipt_drafts WHERE id = $1 AND user_id = $2")
        .bind(draft_id)
        .bind(user_id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(FiscalDraftError::NotFound {
            resource: "fiscal_receipt_draft",
        });
    }
    Ok(())
}

fn build_expense_line_items_from_draft(
    payload: &serde_json::Value,
    total_cents: i64,
    category_id: i64,
    entity_id: Option<i64>,
) -> Result<Vec<LineItemInput>, FiscalDraftError> {
    let raw_items = payload
        .get("items")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    if raw_items.is_empty() {
        return Ok(Vec::new());
    }

    let mut out = Vec::with_capacity(raw_items.len() + 2);
    let mut sum_products: i64 = 0;

    for raw in &raw_items {
        let desc = raw
            .get("description")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| FiscalDraftError::Validation {
                code: "invalid_draft_payload",
                detail: "item description missing".to_owned(),
            })?;
        let item_cents = raw
            .get("price_cents")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        if item_cents <= 0 {
            continue;
        }
        sum_products += item_cents;
        out.push(LineItemInput {
            description: desc.to_owned(),
            item_kind: LineItemKind::Product,
            price: Cents::new(-item_cents),
            comment: None,
            category_id: Some(category_id),
            entity_id,
            friend_notification_intent: None,
            price_to_be_returned: None,
            exchanges: Vec::new(),
            historical_correction_confirmation: false,
        });
    }

    let discount = payload
        .get("discount_cents")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    if discount > 0 {
        out.push(LineItemInput {
            description: "Discount".to_owned(),
            item_kind: LineItemKind::Discount,
            price: Cents::new(discount),
            comment: None,
            category_id: None,
            entity_id: None,
            friend_notification_intent: None,
            price_to_be_returned: None,
            exchanges: Vec::new(),
            historical_correction_confirmation: false,
        });
    }

    let freight = payload
        .get("freight_cents")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    if freight > 0 {
        sum_products += freight;
        out.push(LineItemInput {
            description: "Freight".to_owned(),
            item_kind: LineItemKind::Product,
            price: Cents::new(-freight),
            comment: None,
            category_id: Some(category_id),
            entity_id,
            friend_notification_intent: None,
            price_to_be_returned: None,
            exchanges: Vec::new(),
            historical_correction_confirmation: false,
        });
    }

    let residual = total_cents - sum_products + discount;
    if residual > 0 {
        out.push(LineItemInput {
            description: "Fiscal adjustment".to_owned(),
            item_kind: LineItemKind::Product,
            price: Cents::new(-residual),
            comment: None,
            category_id: Some(category_id),
            entity_id,
            friend_notification_intent: None,
            price_to_be_returned: None,
            exchanges: Vec::new(),
            historical_correction_confirmation: false,
        });
    }

    Ok(out)
}

async fn transfer_draft_attachments_to_tx(
    pool: &PgPool,
    draft_id: i64,
    target_type: &str,
    target_id: i64,
) -> Result<(), FiscalDraftError> {
    sqlx::query(
        "UPDATE active_storage_attachments \
         SET record_type = $1, record_id = $2, name = 'receipts' \
         WHERE record_type = 'FiscalReceiptDraft' AND record_id = $3",
    )
    .bind(target_type)
    .bind(target_id)
    .bind(draft_id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn finalize_converted_draft(
    pool: &PgPool,
    context_id: i64,
    draft: &FiscalDraftRow,
    total_cents: i64,
    target: (&str, i64),
    input: &ConvertDraftInput,
) -> Result<ConvertedTransactionOutcome, FiscalDraftError> {
    let (transactable_type, transactable_id) = target;
    let user_id = draft.user_id;
    let mut line_items_count = 0_usize;
    if input.attach_line_items {
        let items = build_expense_line_items_from_draft(
            &draft.payload,
            total_cents,
            input.category_id,
            input.entity_id,
        )?;
        if !items.is_empty() {
            let saved = replace_line_items_for_tx(
                pool,
                user_id,
                context_id,
                ReplaceLineItemsInput {
                    transactable_type: transactable_type.to_owned(),
                    transactable_id,
                    items,
                },
            )
            .await?
            .map_err(|err| FiscalDraftError::Validation {
                code: "line_item_sync_failed",
                detail: err.to_string(),
            })?;
            line_items_count = saved.len();
        }
    }

    let linked_access_key = draft
        .payload
        .get("access_key")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(ref key) = linked_access_key {
        create_fiscal_document_link(
            pool,
            user_id,
            context_id,
            key,
            transactable_type,
            transactable_id,
        )
        .await
        .map_err(|err| match err {
            FiscalLinkError::Validation { code, detail } => {
                FiscalDraftError::Validation { code, detail }
            }
            FiscalLinkError::NotFound { resource } => FiscalDraftError::NotFound { resource },
            FiscalLinkError::Db(db) => FiscalDraftError::Db(db),
        })?;
    }

    transfer_draft_attachments_to_tx(pool, draft.id, transactable_type, transactable_id).await?;
    delete_fiscal_draft(pool, user_id, draft.id).await?;

    Ok(ConvertedTransactionOutcome {
        transactable_type: transactable_type.to_owned(),
        transactable_id,
        linked_access_key,
        line_items_count,
    })
}

fn extract_ready_header(
    draft: &FiscalDraftRow,
    override_desc: Option<&str>,
) -> Result<(i64, String), FiscalDraftError> {
    if draft.status != "ready" {
        return Err(FiscalDraftError::Validation {
            code: "draft_not_ready",
            detail: "fiscal draft must be ready before converting".to_owned(),
        });
    }
    let total_cents = draft
        .payload
        .get("total_cents")
        .and_then(serde_json::Value::as_i64)
        .filter(|c| *c > 0)
        .ok_or_else(|| FiscalDraftError::Validation {
            code: "invalid_draft_payload",
            detail: "total_cents must be positive".to_owned(),
        })?;
    let issuer = draft
        .payload
        .get("issuer")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("Fiscal Receipt");
    let description = override_desc
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(issuer)
        .chars()
        .take(255)
        .collect::<String>();
    Ok((total_cents, description))
}

pub async fn convert_draft_to_cash_transaction(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: ConvertDraftInput,
) -> Result<ConvertedTransactionOutcome, FiscalDraftError> {
    let draft = find_fiscal_draft(pool, user_id, input.draft_id).await?;
    let (total_cents, description) =
        extract_ready_header(&draft, input.description_override.as_deref())?;

    let (created_tx, _) = create_cash_transaction(
        pool,
        user_id,
        context_id,
        CreateCashTransactionInput {
            description,
            comment: None,
            date: input.date,
            time: None,
            price: Cents::new(-total_cents),
            installments_count: input.installments_count.max(1),
            paid: input.paid,
            user_bank_account_id: None,
            category_ids: vec![input.category_id],
            entity_ids: input.entity_id.into_iter().collect(),
            reference_month_year: None,
            custom_installments: None,
            friend_notification_intent: None,
        },
    )
    .await?
    .map_err(|err| FiscalDraftError::Validation {
        code: "cash_transaction_create_failed",
        detail: format!("{err:?}"),
    })?;

    finalize_converted_draft(
        pool,
        context_id,
        &draft,
        total_cents,
        ("CashTransaction", created_tx.id),
        &input,
    )
    .await
}

pub async fn convert_draft_to_card_transaction(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: ConvertDraftInput,
) -> Result<ConvertedTransactionOutcome, FiscalDraftError> {
    let user_card_id = input.user_card_id.ok_or_else(|| FiscalDraftError::Validation {
        code: "card_required",
        detail: "user_card_id is required to convert to a card transaction".to_owned(),
    })?;
    let draft = find_fiscal_draft(pool, user_id, input.draft_id).await?;
    let (total_cents, description) =
        extract_ready_header(&draft, input.description_override.as_deref())?;

    let (created_tx, _) = create_card_transaction(
        pool,
        user_id,
        context_id,
        CreateCardTransactionInput {
            user_card_id,
            description,
            comment: None,
            date: input.date,
            time: None,
            price: Cents::new(-total_cents),
            installments_count: input.installments_count.max(1),
            paid: input.paid,
            category_ids: vec![input.category_id],
            entity_ids: input.entity_id.into_iter().collect(),
            reference_month_year: None,
            custom_installments: None,
        },
    )
    .await?
    .map_err(|err| FiscalDraftError::Validation {
        code: "card_transaction_create_failed",
        detail: format!("{err:?}"),
    })?;

    finalize_converted_draft(
        pool,
        context_id,
        &draft,
        total_cents,
        ("CardTransaction", created_tx.id),
        &input,
    )
    .await
}
