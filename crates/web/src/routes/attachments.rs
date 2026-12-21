use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use finance_db::{
    AttachmentError, AttachmentRecordType, AttachmentRow, CreateAttachmentInput,
    create_blob_and_attach, delete_owned_attachment, find_owned_attachment,
    find_readable_attachment, list_attachments_for_record,
};
use finance_domain::ErrorCode;
use finance_fiscal::{
    LOCAL_SERVICE_NAME, LocalBlobStore, StorageError, compute_md5_base64, generate_blob_key,
    validate_attachment_input,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io::Cursor;
use ts_rs::TS;

use crate::auth::BearerAuth;
use crate::error::ApiError;
use crate::state::AppState;

const AVATAR_THUMB_MAX_DIM: u32 = 256;

#[derive(Debug, Deserialize)]
pub struct DownloadAttachmentQuery {
    pub variant: Option<String>,
}

fn extract_thumb_key(metadata: Option<&str>) -> Option<String> {
    let raw = metadata?;
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    val.get("thumb_key")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn build_avatar_thumb_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = if img.width() > AVATAR_THUMB_MAX_DIM || img.height() > AVATAR_THUMB_MAX_DIM {
        img.resize(
            AVATAR_THUMB_MAX_DIM,
            AVATAR_THUMB_MAX_DIM,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        img
    };
    let mut out = Cursor::new(Vec::new());
    resized.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[derive(Debug, Deserialize)]
pub struct ListAttachmentsQuery {
    pub record_type: String,
    pub record_id: i64,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AttachmentDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub blob_id: i64,
    pub name: String,
    pub record_type: String,
    #[ts(type = "number")]
    pub record_id: i64,
    pub filename: String,
    pub content_type: Option<String>,
    #[ts(type = "number")]
    pub byte_size: i64,
    pub checksum: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AttachmentListResponse {
    pub attachments: Vec<AttachmentDto>,
}

impl From<AttachmentRow> for AttachmentDto {
    fn from(row: AttachmentRow) -> Self {
        Self {
            id: row.attachment_id,
            blob_id: row.blob_id,
            name: row.name,
            record_type: row.record_type,
            record_id: row.record_id,
            filename: row.filename,
            content_type: row.content_type,
            byte_size: row.byte_size,
            checksum: row.checksum,
            created_at: row.created_at.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string(),
        }
    }
}

fn map_attachment_err(err: AttachmentError) -> ApiError {
    match err {
        AttachmentError::NotFound { resource } => ApiError::not_found(resource),
        AttachmentError::Validation { code, detail } => {
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, code)
                .with_detail(detail)
        }
        AttachmentError::LimitExceeded { name, limit } => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "attachment_limit_exceeded",
        )
        .with_detail(format!("{name} limit is {limit}")),
        AttachmentError::Db(db_err) => ApiError::from(db_err),
    }
}

fn map_storage_err(err: StorageError) -> ApiError {
    match err {
        StorageError::EmptyFile => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "attachment_empty",
        ),
        StorageError::FileTooLarge => ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            ErrorCode::Validation,
            "attachment_too_large",
        ),
        StorageError::UnsupportedContentType(ct) => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "unsupported_content_type",
        )
        .with_detail(ct),
        StorageError::InvalidKey => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_storage_key",
        ),
        StorageError::NotFound => ApiError::not_found("attachment_blob"),
        StorageError::Io(detail) => ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorCode::Database,
            "storage_io_error",
        )
        .with_detail(detail),
    }
}

fn sanitize_header_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("attachment");
    let cleaned: String = base
        .chars()
        .filter(|ch| !ch.is_control() && *ch != '"' && *ch != ';')
        .collect();
    if cleaned.trim().is_empty() {
        "attachment".to_owned()
    } else {
        cleaned
    }
}

pub async fn index(
    auth: BearerAuth,
    State(state): State<AppState>,
    Query(query): Query<ListAttachmentsQuery>,
) -> Result<Json<AttachmentListResponse>, ApiError> {
    let record_type =
        AttachmentRecordType::parse(&query.record_type).map_err(map_attachment_err)?;
    let rows = list_attachments_for_record(&state.db, auth.user_id, record_type, query.record_id)
        .await
        .map_err(map_attachment_err)?;

    Ok(Json(AttachmentListResponse {
        attachments: rows.into_iter().map(AttachmentDto::from).collect(),
    }))
}

struct ParsedMultipartUpload {
    record_type: Option<String>,
    record_id: Option<String>,
    name: Option<String>,
    file_name: Option<String>,
    file_content_type: Option<String>,
    file_bytes: Option<Bytes>,
}

fn bad_multipart(err: impl std::fmt::Display) -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        ErrorCode::Validation,
        "invalid_multipart_payload",
    )
    .with_detail(err.to_string())
}

async fn parse_upload_multipart(
    mut multipart: Multipart,
) -> Result<ParsedMultipartUpload, ApiError> {
    let mut parsed = ParsedMultipartUpload {
        record_type: None,
        record_id: None,
        name: None,
        file_name: None,
        file_content_type: None,
        file_bytes: None,
    };

    while let Some(field) = multipart.next_field().await.map_err(bad_multipart)? {
        match field.name().unwrap_or_default() {
            "record_type" => parsed.record_type = Some(field.text().await.map_err(bad_multipart)?),
            "record_id" => parsed.record_id = Some(field.text().await.map_err(bad_multipart)?),
            "name" => parsed.name = Some(field.text().await.map_err(bad_multipart)?),
            "file" => {
                parsed.file_name = field.file_name().map(str::to_owned);
                parsed.file_content_type = field.content_type().map(str::to_owned);
                parsed.file_bytes = Some(field.bytes().await.map_err(bad_multipart)?);
            }
            _ => {}
        }
    }

    Ok(parsed)
}

pub async fn upload(
    auth: BearerAuth,
    State(state): State<AppState>,
    multipart: Multipart,
) -> Result<(StatusCode, Json<AttachmentDto>), ApiError> {
    let parsed = parse_upload_multipart(multipart).await?;

    let record_type = AttachmentRecordType::parse(parsed.record_type.as_deref().unwrap_or_default())
        .map_err(map_attachment_err)?;
    let record_id: i64 = parsed
        .record_id
        .as_deref()
        .unwrap_or_default()
        .trim()
        .parse()
        .map_err(|_| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "invalid_record_id",
            )
        })?;
    let attachment_name = record_type
        .validate_name(parsed.name.as_deref())
        .map_err(map_attachment_err)?;

    let bytes = parsed.file_bytes.ok_or_else(|| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "missing_attachment_file",
        )
    })?;
    let clean_filename =
        sanitize_header_filename(parsed.file_name.as_deref().unwrap_or("attachment"));
    let normalized_ct = validate_attachment_input(
        &clean_filename,
        parsed.file_content_type.as_deref().unwrap_or(""),
        &bytes,
    )
    .map_err(map_storage_err)?;

    let byte_size = i64::try_from(bytes.len()).map_err(|_| {
        ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            ErrorCode::Validation,
            "attachment_too_large",
        )
    })?;
    let checksum = compute_md5_base64(&bytes);
    let key = generate_blob_key();

    let store = LocalBlobStore::new(&state.config.storage_root).map_err(map_storage_err)?;
    let mut metadata_json: Option<String> = None;
    let mut stored_thumb_key: Option<String> = None;

    if attachment_name == "avatar"
        && let Some(thumb_png) = build_avatar_thumb_png(&bytes)
    {
        let thumb_key = generate_blob_key();
        store
            .put_sharded(&thumb_key, Bytes::from(thumb_png))
            .await
            .map_err(map_storage_err)?;
        metadata_json = Some(json!({ "thumb_key": thumb_key }).to_string());
        stored_thumb_key = Some(thumb_key);
    }

    store.put_sharded(&key, bytes).await.map_err(map_storage_err)?;

    let row = match create_blob_and_attach(
        &state.db,
        auth.user_id,
        CreateAttachmentInput {
            record_type,
            record_id,
            attachment_name: attachment_name.to_owned(),
            key: key.clone(),
            filename: clean_filename,
            content_type: normalized_ct,
            byte_size,
            checksum,
            service_name: LOCAL_SERVICE_NAME.to_owned(),
            metadata_json,
        },
    )
    .await
    {
        Ok(row) => row,
        Err(err) => {
            let _ = store.delete_compat(&key).await;
            if let Some(tk) = stored_thumb_key {
                let _ = store.delete_compat(&tk).await;
            }
            return Err(map_attachment_err(err));
        }
    };

    Ok((StatusCode::CREATED, Json(AttachmentDto::from(row))))
}

pub async fn download(
    auth: BearerAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<DownloadAttachmentQuery>,
) -> Result<Response, ApiError> {
    let row = find_readable_attachment(&state.db, auth.user_id, id)
        .await
        .map_err(map_attachment_err)?;
    let store = LocalBlobStore::new(&state.config.storage_root).map_err(map_storage_err)?;

    if query.variant.as_deref() == Some("thumb") {
        let thumb_bytes = if let Some(thumb_key) = extract_thumb_key(row.metadata.as_deref()) {
            store.get_compat(&thumb_key).await.ok()
        } else {
            None
        };
        let resolved_thumb = if let Some(b) = thumb_bytes {
            Some(b)
        } else {
            let full = store.get_compat(&row.key).await.map_err(map_storage_err)?;
            build_avatar_thumb_png(&full).map(Bytes::from)
        };
        if let Some(png_bytes) = resolved_thumb {
            let mut resp = Response::new(Body::from(png_bytes));
            *resp.status_mut() = StatusCode::OK;
            resp.headers_mut()
                .insert(CONTENT_TYPE, HeaderValue::from_static("image/png"));
            let clean_name = sanitize_header_filename(&row.filename);
            if let Ok(val) = HeaderValue::from_str(&format!("inline; filename=\"thumb-{clean_name}\""))
            {
                resp.headers_mut().insert(CONTENT_DISPOSITION, val);
            }
            return Ok(resp);
        }
    }

    let bytes = store.get_compat(&row.key).await.map_err(map_storage_err)?;

    let mut resp = Response::new(Body::from(bytes));
    *resp.status_mut() = StatusCode::OK;

    let ct = row
        .content_type
        .as_deref()
        .unwrap_or("application/octet-stream");
    if let Ok(val) = HeaderValue::from_str(ct) {
        resp.headers_mut().insert(CONTENT_TYPE, val);
    }
    let clean_name = sanitize_header_filename(&row.filename);
    if let Ok(val) = HeaderValue::from_str(&format!("inline; filename=\"{clean_name}\"")) {
        resp.headers_mut().insert(CONTENT_DISPOSITION, val);
    }

    Ok(resp)
}

pub async fn destroy(
    auth: BearerAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let thumb_key = find_owned_attachment(&state.db, auth.user_id, id)
        .await
        .ok()
        .and_then(|row| extract_thumb_key(row.metadata.as_deref()));

    let orphaned_key = delete_owned_attachment(&state.db, auth.user_id, id)
        .await
        .map_err(map_attachment_err)?;

    if let Some(key) = orphaned_key {
        let store = LocalBlobStore::new(&state.config.storage_root).map_err(map_storage_err)?;
        store.delete_compat(&key).await.map_err(map_storage_err)?;
        if let Some(tk) = thumb_key {
            let _ = store.delete_compat(&tk).await;
        }
    }

    Ok(StatusCode::NO_CONTENT)
}
