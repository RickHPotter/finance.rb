pub mod access_key;
pub mod draft;
pub mod identity_token;
pub mod source_key;
pub mod storage;
pub mod xml_parser;

pub use access_key::{ACCESS_KEY_LENGTH, AccessKey, AccessKeyError, compute_mod11_check_digit};
pub use draft::{FiscalDetails, FiscalDraft, FiscalDraftItem, FiscalItemDetails};
pub use identity_token::{IdentityTokenError, issue_identity_token, verify_identity_token};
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
