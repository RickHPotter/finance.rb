pub mod storage;

pub use storage::{
    ALLOWED_ATTACHMENT_CONTENT_TYPES, LOCAL_SERVICE_NAME, LocalBlobStore, MAX_ATTACHMENT_BYTES,
    StorageError, compute_md5_base64, generate_blob_key, normalize_content_type,
    sharded_blob_path, validate_attachment_input,
};

/// Fiscal XML (NF-e / NFC-e) parsing and OCR pipeline crate (OROCHIMARU-06).
#[must_use]
pub const fn crate_name() -> &'static str {
    "finance-fiscal"
}
