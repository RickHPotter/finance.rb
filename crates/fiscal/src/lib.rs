pub mod access_key;
pub mod draft;
pub mod identity_token;
pub mod ocr;
pub mod sefaz;
pub mod source_key;
pub mod storage;
pub mod xml_parser;

pub use access_key::{ACCESS_KEY_LENGTH, AccessKey, AccessKeyError, compute_mod11_check_digit};
pub use draft::{FiscalDetails, FiscalDraft, FiscalDraftItem, FiscalItemDetails};
pub use identity_token::{IdentityTokenError, issue_identity_token, verify_identity_token};
pub use ocr::{
    ComparisonStatus, ConfidenceLevel, FieldComparison, MAX_OCR_FILE_BYTES, MAX_OCR_OUTPUT_BYTES,
    MAX_OCR_PIXELS, MAX_PDF_PAGES, OcrEngine, OcrExtractError, OcrFieldConfidences,
    OcrItemSnapshot, OcrLine, OcrOutput, OcrParsedItem, OcrReceiptDraft, PreprocessError,
    SourceComparisonReport, StubOcrEngine, SystemTesseractEngine, compare_structured_and_ocr,
    extract_pdf_source_text, parse_brazilian_price_cents, parse_ocr_receipt, parse_tesseract_tsv,
    preprocess_ocr_file,
};
pub use sefaz::{
    MAX_SEFAZ_ITEMS, SefazParseError, build_goias_detail_snapshot, decode_sefaz_bytes,
    extract_goias_embedded_html, is_valid_goias_landing, parse_goias_danfe_html, parse_parana_html,
};
pub use source_key::{ParsedSource, SourceKeyError, parse_fiscal_source};
pub use storage::{
    ALLOWED_ATTACHMENT_CONTENT_TYPES, LOCAL_SERVICE_NAME, LocalBlobStore, MAX_ATTACHMENT_BYTES,
    StorageError, compute_md5_base64, generate_blob_key, normalize_content_type,
    sharded_blob_path, validate_attachment_input,
};
pub use xml_parser::{MAX_FISCAL_ITEMS, MAX_XML_BYTES, XmlParseError, parse_fiscal_xml};

/// Fiscal XML (NF-e / NFC-e) parsing and OCR pipeline crate (OROCHIMARU-06).
#[must_use]
pub const fn crate_name() -> &'static str {
    "finance-fiscal"
}
