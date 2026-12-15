use axum::Json;
use axum::extract::{FromRequest, Multipart, Request, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use finance_db::{FiscalLinkError, create_fiscal_document_link, find_duplicate_fiscal_links};
use finance_domain::ErrorCode;
use finance_fiscal::{
    AccessKey, FiscalDetails, FiscalDraft, FiscalDraftItem, MAX_XML_BYTES, ParsedSource,
    SourceKeyError, XmlParseError, issue_identity_token, parse_fiscal_source, parse_fiscal_xml,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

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
pub struct FiscalParseResponse {
    pub draft: Option<FiscalDraftDto>,
    pub normalized_source: Option<String>,
    pub resolved_access_key: Option<String>,
    pub duplicate_transaction: bool,
    pub lookup_required: bool,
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

async fn extract_parse_input(
    state: &AppState,
    req: Request,
) -> Result<(Option<String>, Option<String>), ApiError> {
    let is_multipart = req
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.to_ascii_lowercase().starts_with("multipart/form-data"));

    if is_multipart {
        let mut multipart = Multipart::from_request(req, state).await.map_err(|err| {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                ErrorCode::Validation,
                "invalid_multipart_payload",
            )
            .with_detail(err.to_string())
        })?;
        let mut xml: Option<String> = None;
        let mut source: Option<String> = None;
        while let Some(field) = multipart.next_field().await.map_err(|err| {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                ErrorCode::Validation,
                "invalid_multipart_payload",
            )
            .with_detail(err.to_string())
        })? {
            match field.name().unwrap_or_default() {
                "file" => {
                    let bytes = field.bytes().await.map_err(|err| {
                        ApiError::new(
                            StatusCode::BAD_REQUEST,
                            ErrorCode::Validation,
                            "invalid_multipart_payload",
                        )
                        .with_detail(err.to_string())
                    })?;
                    if bytes.len() > MAX_XML_BYTES {
                        return Err(map_xml_err(&XmlParseError::EmptyOrTooLarge));
                    }
                    let txt = String::from_utf8(bytes.to_vec())
                        .map_err(|_| map_xml_err(&XmlParseError::Unreadable))?;
                    xml = Some(txt);
                }
                "source" => {
                    let txt = field.text().await.map_err(|err| {
                        ApiError::new(
                            StatusCode::BAD_REQUEST,
                            ErrorCode::Validation,
                            "invalid_multipart_payload",
                        )
                        .with_detail(err.to_string())
                    })?;
                    source = Some(txt);
                }
                _ => {}
            }
        }
        return Ok((xml, source));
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
    Ok((payload.xml, payload.source))
}

pub async fn parse(
    ActiveContext { user_id, context }: ActiveContext,
    State(state): State<AppState>,
    req: Request,
) -> Result<(StatusCode, Json<FiscalParseResponse>), ApiError> {
    let context_id = context.id;
    let (xml_opt, source_opt) = extract_parse_input(&state, req).await?;

    if let Some(xml) = xml_opt {
        let draft = parse_fiscal_xml(&xml).map_err(|err| map_xml_err(&err))?;
        let access_key = draft.access_key.clone().unwrap_or_default();
        let identity_token =
            issue_identity_token(&state.config.jwt_secret, user_id, &access_key).map_err(|_| {
                ApiError::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    ErrorCode::Validation,
                    "access_key_invalid",
                )
            })?;
        let duplicates = find_duplicate_fiscal_links(&state.db, user_id, context_id, &access_key)
            .await
            .map_err(map_link_err)?;

        return Ok((
            StatusCode::OK,
            Json(FiscalParseResponse {
                draft: Some(dto_from_draft(draft, identity_token)),
                normalized_source: Some(access_key.clone()),
                resolved_access_key: Some(access_key),
                duplicate_transaction: !duplicates.is_empty(),
                lookup_required: false,
            }),
        ));
    }

    let raw_source = source_opt.as_deref().unwrap_or("").trim();
    if raw_source.is_empty() {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "upload_fiscal_file",
        ));
    }

    let parsed = parse_fiscal_source(raw_source).map_err(|err| map_source_err(&err))?;
    let (normalized, key): (String, AccessKey) = match parsed {
        ParsedSource::AccessKey(k) => (k.as_str().to_owned(), k),
        ParsedSource::GoiasUrl { url, access_key } => (url, access_key),
    };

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
            normalized_source: Some(normalized),
            resolved_access_key: Some(key.as_str().to_owned()),
            duplicate_transaction: !duplicates.is_empty(),
            lookup_required: true,
        }),
    ))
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
