use axum::Json;
use axum::extract::{FromRequest, Multipart, Request, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use finance_db::{FiscalLinkError, create_fiscal_document_link, find_duplicate_fiscal_links};
use finance_domain::ErrorCode;
use finance_fiscal::{
    AccessKey, FiscalDetails, FiscalDraft, FiscalDraftItem, MAX_XML_BYTES, OcrEngine,
    OcrExtractError, OcrFieldConfidences, ParsedSource, PreprocessError, SefazParseError,
    SourceKeyError, SystemTesseractEngine, XmlParseError, decode_sefaz_bytes,
    extract_pdf_source_text, is_valid_goias_landing, issue_identity_token, parse_fiscal_source,
    parse_fiscal_xml, parse_goias_danfe_html, parse_ocr_receipt, preprocess_ocr_file,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::process::Command;
use ts_rs::TS;
use uuid::Uuid;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ParseFiscalImportRequest {
    #[ts(optional)]
    pub xml: Option<String>,
    #[ts(optional)]
    pub source: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct FiscalDraftDto {
    pub access_key: Option<String>,
    pub issuer: Option<String>,
    pub issued_at: Option<String>,
    #[ts(type = "number")]
    pub total_cents: i64,
    #[ts(type = "number")]
    pub difference_cents: i64,
    pub items: Vec<FiscalDraftItem>,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fiscal_details: Option<FiscalDetails>,
    #[ts(type = "number")]
    pub discount_cents: i64,
    #[ts(type = "number")]
    pub freight_cents: i64,
    pub identity_token: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct OcrReviewDto {
    pub field_confidences: OcrFieldConfidences,
    pub source_engine: String,
    #[ts(type = "number")]
    pub processing_ms: u64,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct FiscalParseResponse {
    pub draft: Option<FiscalDraftDto>,
    pub normalized_source: Option<String>,
    pub resolved_access_key: Option<String>,
    pub duplicate_transaction: bool,
    pub lookup_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ocr_review: Option<OcrReviewDto>,
}

#[derive(Debug, Deserialize)]
pub struct LinkFiscalDocumentRequest {
    pub access_key: String,
    pub transactable_type: String,
    pub transactable_id: i64,
}

#[derive(Debug, Serialize)]
pub struct FiscalLinkResponse {
    pub id: i64,
    pub access_key: String,
    pub transactable_type: String,
    pub transactable_id: i64,
}

fn map_xml_err(err: &XmlParseError) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        err.error_key(),
    )
    .with_detail(err.to_string())
}

fn map_source_err(err: &SourceKeyError) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        err.error_key(),
    )
    .with_detail(err.to_string())
}

fn map_preprocess_err(err: &PreprocessError) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        err.error_key(),
    )
    .with_detail(err.to_string())
}

fn map_ocr_err(err: &OcrExtractError) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        err.error_key(),
    )
    .with_detail(err.to_string())
}

fn map_link_err(err: FiscalLinkError) -> ApiError {
    match err {
        FiscalLinkError::Validation { code, detail } => {
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, code)
                .with_detail(detail)
        }
        FiscalLinkError::NotFound { resource } => ApiError::not_found(resource),
        FiscalLinkError::Db(db) => ApiError::from(db),
    }
}

fn dto_from_draft(draft: FiscalDraft, identity_token: String) -> FiscalDraftDto {
    let difference_cents = draft.difference_cents();
    FiscalDraftDto {
        access_key: draft.access_key,
        issuer: draft.issuer,
        issued_at: draft.issued_at,
        total_cents: draft.total_cents,
        difference_cents,
        items: draft.items,
        source: draft.source,
        fiscal_details: draft.fiscal_details,
        discount_cents: draft.discount_cents,
        freight_cents: draft.freight_cents,
        identity_token,
    }
}

enum ParseInput {
    Xml(String),
    Source(String),
    BinaryFile { filename: String, bytes: Vec<u8> },
}

fn bad_multipart(err: impl std::fmt::Display) -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        ErrorCode::Validation,
        "invalid_multipart_payload",
    )
    .with_detail(err.to_string())
}

async fn extract_parse_input(state: &AppState, req: Request) -> Result<ParseInput, ApiError> {
    let is_multipart = req
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.to_ascii_lowercase().starts_with("multipart/form-data"));

    if is_multipart {
        let mut multipart = Multipart::from_request(req, state)
            .await
            .map_err(bad_multipart)?;
        let mut file_entry: Option<(String, Vec<u8>)> = None;
        let mut source: Option<String> = None;

        while let Some(field) = multipart.next_field().await.map_err(bad_multipart)? {
            match field.name().unwrap_or_default() {
                "file" => {
                    let filename = field.file_name().unwrap_or("upload.xml").to_owned();
                    let bytes = field.bytes().await.map_err(bad_multipart)?;
                    if bytes.len() > MAX_XML_BYTES {
                        return Err(map_xml_err(&XmlParseError::EmptyOrTooLarge));
                    }
                    file_entry = Some((filename, bytes.to_vec()));
                }
                "source" => source = Some(field.text().await.map_err(bad_multipart)?),
                _ => {}
            }
        }

        if let Some((filename, bytes)) = file_entry {
            let ext = Path::new(&filename)
                .extension()
                .and_then(|e| e.to_str())
                .map_or_default(str::to_ascii_lowercase);
            if ext == "xml" || ext.is_empty() {
                let txt = String::from_utf8(bytes)
                    .map_err(|_| map_xml_err(&XmlParseError::Unreadable))?;
                return Ok(ParseInput::Xml(txt));
            }
            return Ok(ParseInput::BinaryFile { filename, bytes });
        }

        return Ok(ParseInput::Source(source.unwrap_or_default()));
    }

    let Json(payload) = Json::<ParseFiscalImportRequest>::from_request(req, state)
        .await
        .map_err(|err| {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                ErrorCode::Validation,
                "invalid_json_payload",
            )
            .with_detail(err.to_string())
        })?;
    if let Some(xml) = payload.xml {
        return Ok(ParseInput::Xml(xml));
    }
    Ok(ParseInput::Source(payload.source.unwrap_or_default()))
}

fn map_sefaz_err(err: &SefazParseError) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        err.error_key(),
    )
}

async fn fetch_goias_danfe_html(url: &str, access_key: &AccessKey) -> Result<String, ApiError> {
    let cookie_jar =
        std::env::temp_dir().join(format!("finance_sefaz_go_{}.cookies", Uuid::new_v4().simple()));

    let result = async {
        let landing_out = Command::new("curl")
            .args([
                "--silent",
                "--show-error",
                "--fail",
                "--location",
                "--connect-timeout",
                "6",
                "--max-time",
                "12",
                "--max-filesize",
                "1048576",
                "-H",
                "Accept: text/html",
                "-c",
            ])
            .arg(&cookie_jar)
            .arg("--")
            .arg(url)
            .output()
            .await
            .map_err(|_| {
                ApiError::new(
                    StatusCode::BAD_GATEWAY,
                    ErrorCode::Internal,
                    "consultation_unavailable",
                )
            })?;

        if !landing_out.status.success() {
            return Err(ApiError::new(
                StatusCode::BAD_GATEWAY,
                ErrorCode::Internal,
                "consultation_unavailable",
            ));
        }

        let landing_html = decode_sefaz_bytes(&landing_out.stdout);
        if !is_valid_goias_landing(&landing_html, access_key) {
            return Err(ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "goias_rejected",
            ));
        }

        let detail_url = format!(
            "https://nfeweb.sefaz.go.gov.br/nfeweb/sites/nfce/render/danfeNFCe?chNFe={}",
            access_key.as_str()
        );
        let danfe_out = Command::new("curl")
            .args([
                "--silent",
                "--show-error",
                "--fail",
                "--location",
                "--connect-timeout",
                "6",
                "--max-time",
                "12",
                "--max-filesize",
                "1048576",
                "-H",
                "Accept: text/html",
                "-b",
            ])
            .arg(&cookie_jar)
            .arg("--")
            .arg(&detail_url)
            .output()
            .await
            .map_err(|_| {
                ApiError::new(
                    StatusCode::BAD_GATEWAY,
                    ErrorCode::Internal,
                    "consultation_unavailable",
                )
            })?;

        if !danfe_out.status.success() {
            return Err(ApiError::new(
                StatusCode::BAD_GATEWAY,
                ErrorCode::Internal,
                "consultation_unavailable",
            ));
        }

        Ok(decode_sefaz_bytes(&danfe_out.stdout))
    }
    .await;

    let _ = std::fs::remove_file(&cookie_jar);
    result
}

async fn handle_source_parse(
    state: &AppState,
    user_id: i64,
    context_id: i64,
    raw_source: &str,
) -> Result<(StatusCode, Json<FiscalParseResponse>), ApiError> {
    let trimmed = raw_source.trim();
    if trimmed.is_empty() {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "upload_fiscal_file",
        ));
    }

    let parsed = parse_fiscal_source(trimmed).map_err(|err| map_source_err(&err))?;
    match parsed {
        ParsedSource::AccessKey(key) => {
            if key.model() == "55" {
                return Err(ApiError::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    ErrorCode::Validation,
                    "nfe_xml_required",
                ));
            }

            let duplicates =
                find_duplicate_fiscal_links(&state.db, user_id, context_id, key.as_str())
                    .await
                    .map_err(map_link_err)?;

            Ok((
                StatusCode::OK,
                Json(FiscalParseResponse {
                    draft: None,
                    normalized_source: Some(key.as_str().to_owned()),
                    resolved_access_key: Some(key.as_str().to_owned()),
                    duplicate_transaction: !duplicates.is_empty(),
                    lookup_required: true,
                    ocr_review: None,
                }),
            ))
        }
        ParsedSource::GoiasUrl { url, access_key } => {
            if access_key.model() != "65" || access_key.state_code() != "52" {
                return Err(ApiError::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    ErrorCode::Validation,
                    "goias_url_required",
                ));
            }

            let duplicates =
                find_duplicate_fiscal_links(&state.db, user_id, context_id, access_key.as_str())
                    .await
                    .map_err(map_link_err)?;
            let danfe_html = fetch_goias_danfe_html(&url, &access_key).await?;
            let draft = parse_goias_danfe_html(&access_key, &danfe_html)
                .map_err(|err| map_sefaz_err(&err))?;
            let identity_token =
                issue_identity_token(&state.config.jwt_secret, user_id, access_key.as_str())
                    .unwrap_or_default();

            Ok((
                StatusCode::OK,
                Json(FiscalParseResponse {
                    draft: Some(dto_from_draft(draft, identity_token)),
                    normalized_source: Some(url),
                    resolved_access_key: Some(access_key.as_str().to_owned()),
                    duplicate_transaction: !duplicates.is_empty(),
                    lookup_required: false,
                    ocr_review: None,
                }),
            ))
        }
    }
}

async fn handle_binary_file_parse(
    state: &AppState,
    user_id: i64,
    context_id: i64,
    filename: &str,
    bytes: &[u8],
) -> Result<(StatusCode, Json<FiscalParseResponse>), ApiError> {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map_or_default(str::to_ascii_lowercase);
    if !matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "heic" | "heif" | "tiff" | "tif" | "pdf"
    ) {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "upload_fiscal_file",
        ));
    }

    let work_dir = std::env::temp_dir().join(format!("finance_ocr_{}", Uuid::new_v4().simple()));
    std::fs::create_dir_all(&work_dir)
        .map_err(|_| map_preprocess_err(&PreprocessError::UnreadableImage))?;
    let upload_path = work_dir.join(format!("source.{ext}"));
    if std::fs::write(&upload_path, bytes).is_err() {
        let _ = std::fs::remove_dir_all(&work_dir);
        return Err(map_preprocess_err(&PreprocessError::UnreadableImage));
    }

    if ext == "pdf"
        && let Ok(Some(pdf_source)) = extract_pdf_source_text(&upload_path)
    {
        let _ = std::fs::remove_dir_all(&work_dir);
        return handle_source_parse(state, user_id, context_id, &pdf_source).await;
    }

    let pre_res = preprocess_ocr_file(&upload_path, &work_dir);
    let ocr_res = pre_res.map_err(|err| map_preprocess_err(&err)).and_then(|pages| {
        SystemTesseractEngine
            .extract(&pages)
            .map_err(|err| map_ocr_err(&err))
    });
    let _ = std::fs::remove_dir_all(&work_dir);
    let ocr_output = ocr_res?;

    let receipt = parse_ocr_receipt(&ocr_output);
    let draft = receipt.to_fiscal_draft();
    let (identity_token, duplicate_transaction) = match receipt.access_key.as_deref() {
        Some(key) => {
            let tok = issue_identity_token(&state.config.jwt_secret, user_id, key)
                .unwrap_or_default();
            let dup = find_duplicate_fiscal_links(&state.db, user_id, context_id, key)
                .await
                .map_err(map_link_err)?;
            (tok, !dup.is_empty())
        }
        None => (String::new(), false),
    };

    Ok((
        StatusCode::OK,
        Json(FiscalParseResponse {
            normalized_source: receipt.access_key.clone(),
            resolved_access_key: receipt.access_key,
            draft: Some(dto_from_draft(draft, identity_token)),
            duplicate_transaction,
            lookup_required: false,
            ocr_review: Some(OcrReviewDto {
                field_confidences: receipt.field_confidences,
                source_engine: receipt.source_engine,
                processing_ms: receipt.processing_ms,
            }),
        }),
    ))
}

pub async fn parse(
    ActiveContext { user_id, context }: ActiveContext,
    State(state): State<AppState>,
    req: Request,
) -> Result<(StatusCode, Json<FiscalParseResponse>), ApiError> {
    let context_id = context.id;
    match extract_parse_input(&state, req).await? {
        ParseInput::Xml(xml) => {
            let draft = parse_fiscal_xml(&xml).map_err(|err| map_xml_err(&err))?;
            let access_key = draft.access_key.clone().unwrap_or_default();
            let identity_token =
                issue_identity_token(&state.config.jwt_secret, user_id, &access_key).map_err(
                    |_| {
                        ApiError::new(
                            StatusCode::UNPROCESSABLE_ENTITY,
                            ErrorCode::Validation,
                            "access_key_invalid",
                        )
                    },
                )?;
            let duplicates =
                find_duplicate_fiscal_links(&state.db, user_id, context_id, &access_key)
                    .await
                    .map_err(map_link_err)?;

            Ok((
                StatusCode::OK,
                Json(FiscalParseResponse {
                    draft: Some(dto_from_draft(draft, identity_token)),
                    normalized_source: Some(access_key.clone()),
                    resolved_access_key: Some(access_key),
                    duplicate_transaction: !duplicates.is_empty(),
                    lookup_required: false,
                    ocr_review: None,
                }),
            ))
        }
        ParseInput::Source(source) => {
            handle_source_parse(&state, user_id, context_id, &source).await
        }
        ParseInput::BinaryFile { filename, bytes } => {
            handle_binary_file_parse(&state, user_id, context_id, &filename, &bytes).await
        }
    }
}

pub async fn link_document(
    ActiveContext { user_id, context }: ActiveContext,
    State(state): State<AppState>,
    Json(payload): Json<LinkFiscalDocumentRequest>,
) -> Result<(StatusCode, Json<FiscalLinkResponse>), ApiError> {
    let row = create_fiscal_document_link(
        &state.db,
        user_id,
        context.id,
        &payload.access_key,
        &payload.transactable_type,
        payload.transactable_id,
    )
    .await
    .map_err(map_link_err)?;

    Ok((
        StatusCode::CREATED,
        Json(FiscalLinkResponse {
            id: row.id,
            access_key: row.access_key,
            transactable_type: row.transactable_type,
            transactable_id: row.transactable_id,
        }),
    ))
}
