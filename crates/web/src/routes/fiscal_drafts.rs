use axum::Json;
use axum::body::Bytes;
use axum::extract::{Multipart, Path, State};
use axum::http::StatusCode;
use finance_db::{
    AttachmentRecordType, ConvertDraftInput, ConvertedTransactionOutcome, CreateAttachmentInput,
    FiscalDraftError, FiscalDraftRow, convert_draft_to_card_transaction,
    convert_draft_to_cash_transaction, create_blob_and_attach, create_ocr_draft_with_status,
    create_ready_fiscal_draft, delete_fiscal_draft, find_fiscal_draft, list_attachments_for_record,
    list_fiscal_drafts, update_ocr_draft_outcome,
};
use finance_domain::ErrorCode;
use finance_fiscal::{
    LOCAL_SERVICE_NAME, LocalBlobStore, OcrEngine, SystemTesseractEngine, compute_md5_base64,
    generate_blob_key, parse_ocr_receipt, preprocess_ocr_file, validate_attachment_input,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::auth::BearerAuth;
use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::routes::exchanges::parse_date;
use crate::state::AppState;

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct FiscalReceiptDraftDto {
    #[ts(type = "number")]
    pub id: i64,
    pub status: String,
    pub ocr_error: Option<String>,
    #[ts(type = "unknown")]
    pub payload: serde_json::Value,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct FiscalReceiptDraftListResponse {
    pub drafts: Vec<FiscalReceiptDraftDto>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateFiscalReceiptDraftRequest {
    #[ts(type = "unknown")]
    pub draft: serde_json::Value,
    #[ts(optional)]
    pub duplicate_confirmed: Option<bool>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ConvertFiscalDraftRequest {
    #[ts(type = "number")]
    pub category_id: i64,
    #[ts(optional)]
    pub description: Option<String>,
    pub date: String,
    #[ts(optional)]
    pub paid: Option<bool>,
    #[ts(optional)]
    pub installments_count: Option<u32>,
    #[ts(type = "number | null", optional)]
    pub user_card_id: Option<i64>,
    #[ts(type = "number | null", optional)]
    pub entity_id: Option<i64>,
    #[ts(optional)]
    pub attach_line_items: Option<bool>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ConvertFiscalDraftResponse {
    pub transactable_type: String,
    #[ts(type = "number")]
    pub transactable_id: i64,
    pub linked_access_key: Option<String>,
    #[ts(type = "number")]
    pub line_items_count: usize,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct OcrQueuedResponse {
    pub ocr_queued: bool,
    #[ts(type = "number")]
    pub draft_id: i64,
    pub status: String,
}

impl From<FiscalDraftRow> for FiscalReceiptDraftDto {
    fn from(row: FiscalDraftRow) -> Self {
        Self {
            id: row.id,
            status: row.status,
            ocr_error: row.ocr_error,
            payload: row.payload,
            created_at: row.created_at.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string(),
            updated_at: row.updated_at.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string(),
        }
    }
}

impl From<ConvertedTransactionOutcome> for ConvertFiscalDraftResponse {
    fn from(o: ConvertedTransactionOutcome) -> Self {
        Self {
            transactable_type: o.transactable_type,
            transactable_id: o.transactable_id,
            linked_access_key: o.linked_access_key,
            line_items_count: o.line_items_count,
        }
    }
}

fn map_draft_err(err: FiscalDraftError) -> ApiError {
    match err {
        FiscalDraftError::NotFound { resource } => ApiError::not_found(resource),
        FiscalDraftError::DuplicateDraft { existing_id } => ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::Conflict,
            "duplicate_fiscal_draft",
        )
        .with_detail(format!("existing_draft_id:{existing_id}")),
        FiscalDraftError::Validation { code, detail } => {
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, code)
                .with_detail(detail)
        }
        FiscalDraftError::Db(db) => ApiError::from(db),
    }
}

pub async fn index(
    auth: BearerAuth,
    State(state): State<AppState>,
) -> Result<Json<FiscalReceiptDraftListResponse>, ApiError> {
    let rows = list_fiscal_drafts(&state.db, auth.user_id)
        .await
        .map_err(map_draft_err)?;
    Ok(Json(FiscalReceiptDraftListResponse {
        drafts: rows.into_iter().map(FiscalReceiptDraftDto::from).collect(),
    }))
}

pub async fn show(
    auth: BearerAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<FiscalReceiptDraftDto>, ApiError> {
    let row = find_fiscal_draft(&state.db, auth.user_id, id)
        .await
        .map_err(map_draft_err)?;
    Ok(Json(FiscalReceiptDraftDto::from(row)))
}

pub async fn create(
    auth: BearerAuth,
    State(state): State<AppState>,
    Json(req): Json<CreateFiscalReceiptDraftRequest>,
) -> Result<(StatusCode, Json<FiscalReceiptDraftDto>), ApiError> {
    let row = create_ready_fiscal_draft(
        &state.db,
        auth.user_id,
        &state.config.jwt_secret,
        req.draft,
        req.duplicate_confirmed.unwrap_or(false),
    )
    .await
    .map_err(map_draft_err)?;

    Ok((StatusCode::CREATED, Json(FiscalReceiptDraftDto::from(row))))
}

pub async fn destroy(
    auth: BearerAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    delete_fiscal_draft(&state.db, auth.user_id, id)
        .await
        .map_err(map_draft_err)?;
    Ok(StatusCode::NO_CONTENT)
}

fn run_ocr_on_source_bytes(bytes: &[u8], filename: &str) -> Result<serde_json::Value, String> {
    let ext = std::path::Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map_or_else(|| "jpg".to_owned(), str::to_ascii_lowercase);
    let work_dir = std::env::temp_dir().join(format!("retry_ocr_{}", Uuid::new_v4().simple()));
    std::fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;

    let src_file = work_dir.join(format!("source.{ext}"));
    let result = std::fs::write(&src_file, bytes)
        .map_err(|e| e.to_string())
        .and_then(|()| preprocess_ocr_file(&src_file, &work_dir).map_err(|e| e.to_string()))
        .and_then(|pages| SystemTesseractEngine.extract(&pages).map_err(|e| e.to_string()))
        .and_then(|out| {
            let fiscal = parse_ocr_receipt(&out).to_fiscal_draft();
            serde_json::to_value(fiscal).map_err(|e| e.to_string())
        });

    let _ = std::fs::remove_dir_all(&work_dir);
    result
}

pub async fn retry_ocr(
    auth: BearerAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<FiscalReceiptDraftDto>, ApiError> {
    let draft = find_fiscal_draft(&state.db, auth.user_id, id)
        .await
        .map_err(map_draft_err)?;
    if draft.status != "failed" {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "draft_not_failed",
        ));
    }

    let attachments = list_attachments_for_record(
        &state.db,
        auth.user_id,
        AttachmentRecordType::FiscalReceiptDraft,
        draft.id,
    )
    .await
    .map_err(|err| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "missing_source_attachment",
        )
        .with_detail(err.to_string())
    })?;

    let source = attachments
        .into_iter()
        .find(|a| a.name == "source")
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "missing_source_attachment",
            )
        })?;

    let store = LocalBlobStore::new(&state.config.storage_root).map_err(|err| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorCode::Database,
            "storage_io_error",
        )
        .with_detail(err.to_string())
    })?;
    let bytes = store.get_compat(&source.key).await.map_err(|err| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "missing_source_attachment",
        )
        .with_detail(err.to_string())
    })?;

    let updated = match run_ocr_on_source_bytes(&bytes, &source.filename) {
        Ok(payload) => update_ocr_draft_outcome(&state.db, auth.user_id, id, "ready", payload, None)
            .await
            .map_err(map_draft_err)?,
        Err(err_msg) => update_ocr_draft_outcome(
            &state.db,
            auth.user_id,
            id,
            "failed",
            serde_json::json!({}),
            Some(&err_msg),
        )
        .await
        .map_err(map_draft_err)?,
    };

    Ok(Json(FiscalReceiptDraftDto::from(updated)))
}

pub async fn convert_cash(
    ActiveContext { user_id, context }: ActiveContext,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<ConvertFiscalDraftRequest>,
) -> Result<(StatusCode, Json<ConvertFiscalDraftResponse>), ApiError> {
    let date = parse_date(&req.date)?;
    let outcome = convert_draft_to_cash_transaction(
        &state.db,
        user_id,
        context.id,
        ConvertDraftInput {
            draft_id: id,
            category_id: req.category_id,
            description_override: req.description,
            date,
            paid: req.paid,
            installments_count: req.installments_count.unwrap_or(1),
            user_card_id: None,
            entity_id: req.entity_id,
            attach_line_items: req.attach_line_items.unwrap_or(true),
        },
    )
    .await
    .map_err(map_draft_err)?;

    Ok((
        StatusCode::CREATED,
        Json(ConvertFiscalDraftResponse::from(outcome)),
    ))
}

pub async fn convert_card(
    ActiveContext { user_id, context }: ActiveContext,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<ConvertFiscalDraftRequest>,
) -> Result<(StatusCode, Json<ConvertFiscalDraftResponse>), ApiError> {
    let date = parse_date(&req.date)?;
    let outcome = convert_draft_to_card_transaction(
        &state.db,
        user_id,
        context.id,
        ConvertDraftInput {
            draft_id: id,
            category_id: req.category_id,
            description_override: req.description,
            date,
            paid: req.paid,
            installments_count: req.installments_count.unwrap_or(1),
            user_card_id: req.user_card_id,
            entity_id: req.entity_id,
            attach_line_items: req.attach_line_items.unwrap_or(true),
        },
    )
    .await
    .map_err(map_draft_err)?;

    Ok((
        StatusCode::CREATED,
        Json(ConvertFiscalDraftResponse::from(outcome)),
    ))
}

async fn read_ocr_upload_field(
    mut multipart: Multipart,
) -> Result<(String, String, Bytes), ApiError> {
    while let Some(field) = multipart.next_field().await.map_err(|err| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            ErrorCode::Validation,
            "invalid_multipart_payload",
        )
        .with_detail(err.to_string())
    })? {
        if field.name() == Some("file") {
            let fname = field.file_name().unwrap_or("receipt.jpg").to_owned();
            let ct = field.content_type().unwrap_or("image/jpeg").to_owned();
            let data = field.bytes().await.map_err(|err| {
                ApiError::new(
                    StatusCode::BAD_REQUEST,
                    ErrorCode::Validation,
                    "invalid_multipart_payload",
                )
                .with_detail(err.to_string())
            })?;
            return Ok((fname, ct, data));
        }
    }
    Err(ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        "missing_attachment_file",
    ))
}

/// Queues a `processing` `FiscalReceiptDraft` with its `"source"` blob attached
/// for asynchronous execution by `finance-jobs` (`202 Accepted`).
pub async fn ocr_upload(
    auth: BearerAuth,
    State(state): State<AppState>,
    multipart: Multipart,
) -> Result<(StatusCode, Json<OcrQueuedResponse>), ApiError> {
    let (filename, content_type, bytes) = read_ocr_upload_field(multipart).await?;
    let clean_name = filename.rsplit(['/', '\\']).next().unwrap_or("receipt.jpg").to_owned();
    let normalized_ct =
        validate_attachment_input(&clean_name, &content_type, &bytes).map_err(|err| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "unsupported_content_type",
            )
            .with_detail(err.to_string())
        })?;
    let byte_size = i64::try_from(bytes.len()).map_err(|_| {
        ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            ErrorCode::Validation,
            "attachment_too_large",
        )
    })?;
    let checksum = compute_md5_base64(&bytes);
    let key = generate_blob_key();

    let draft = create_ocr_draft_with_status(
        &state.db,
        auth.user_id,
        "processing",
        serde_json::json!({}),
        None,
    )
    .await
    .map_err(map_draft_err)?;

    let store = LocalBlobStore::new(&state.config.storage_root).map_err(|err| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorCode::Database,
            "storage_io_error",
        )
        .with_detail(err.to_string())
    })?;
    if let Err(err) = store.put_sharded(&key, bytes).await {
        let _ = delete_fiscal_draft(&state.db, auth.user_id, draft.id).await;
        return Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorCode::Database,
            "storage_io_error",
        )
        .with_detail(err.to_string()));
    }

    if let Err(err) = create_blob_and_attach(
        &state.db,
        auth.user_id,
        CreateAttachmentInput {
            record_type: AttachmentRecordType::FiscalReceiptDraft,
            record_id: draft.id,
            attachment_name: "source".to_owned(),
            key: key.clone(),
            filename: clean_name,
            content_type: normalized_ct,
            byte_size,
            checksum,
            service_name: LOCAL_SERVICE_NAME.to_owned(),
            metadata_json: None,
        },
    )
    .await
    {
        let _ = store.delete_compat(&key).await;
        let _ = delete_fiscal_draft(&state.db, auth.user_id, draft.id).await;
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "attachment_save_failed",
        )
        .with_detail(err.to_string()));
    }

    Ok((
        StatusCode::ACCEPTED,
        Json(OcrQueuedResponse {
            ocr_queued: true,
            draft_id: draft.id,
            status: "processing".to_owned(),
        }),
    ))
}
