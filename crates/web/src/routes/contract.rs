use axum::Json;
use axum::extract::State;
use finance_fiscal::{
    ALLOWED_ATTACHMENT_CONTENT_TYPES, MAX_ATTACHMENT_BYTES, MAX_FISCAL_ITEMS, MAX_OCR_PIXELS,
    MAX_PDF_PAGES, MAX_XML_BYTES,
};
use serde::Serialize;
use ts_rs::TS;

use crate::spa::has_embedded_spa;
use crate::state::AppState;

#[derive(Debug, Serialize, TS)]
#[allow(clippy::struct_excessive_bools)]
#[ts(export)]
pub struct ContractFeatures {
    pub tauri_desktop: bool,
    pub pwa: bool,
    pub embedded_spa: bool,
    pub background_worker: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ApiContractResponse {
    pub service: String,
    pub version: String,
    pub app_env: String,
    #[ts(type = "number")]
    pub max_attachment_bytes: usize,
    #[ts(type = "number")]
    pub max_xml_bytes: usize,
    #[ts(type = "number")]
    pub max_ocr_pixels: u64,
    #[ts(type = "number")]
    pub max_pdf_pages: usize,
    #[ts(type = "number")]
    pub max_fiscal_items: usize,
    pub supported_fiscal_models: Vec<String>,
    pub supported_locales: Vec<String>,
    pub supported_attachment_content_types: Vec<String>,
    pub features: ContractFeatures,
}

pub async fn show(State(state): State<AppState>) -> Json<ApiContractResponse> {
    Json(ApiContractResponse {
        service: "finance-web".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        app_env: state.config.env.as_str().to_owned(),
        max_attachment_bytes: MAX_ATTACHMENT_BYTES,
        max_xml_bytes: MAX_XML_BYTES,
        max_ocr_pixels: MAX_OCR_PIXELS,
        max_pdf_pages: MAX_PDF_PAGES,
        max_fiscal_items: MAX_FISCAL_ITEMS,
        supported_fiscal_models: vec!["55".to_owned(), "65".to_owned()],
        supported_locales: vec!["en".to_owned(), "pt-BR".to_owned()],
        supported_attachment_content_types: ALLOWED_ATTACHMENT_CONTENT_TYPES
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        features: ContractFeatures {
            tauri_desktop: true,
            pwa: true,
            embedded_spa: has_embedded_spa(),
            background_worker: true,
        },
    })
}
