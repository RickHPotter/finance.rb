use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use md5::{Digest, Md5};
use object_store::local::LocalFileSystem;
use object_store::path::Path as ObjectPath;
use object_store::{Error as ObjectStoreError, ObjectStore, PutPayload};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;
use uuid::Uuid;

pub const MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;
pub const LOCAL_SERVICE_NAME: &str = "local";

pub const ALLOWED_ATTACHMENT_CONTENT_TYPES: &[&str] = &[
    "application/json",
    "application/pdf",
    "image/jpeg",
    "image/png",
    "image/webp",
    "image/gif",
    "image/heic",
    "image/heif",
    "image/tiff",
    "application/xml",
    "text/xml",
    "text/html",
];

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("attachment cannot be empty")]
    EmptyFile,
    #[error("attachment exceeds maximum size of 10 MiB")]
    FileTooLarge,
    #[error("unsupported attachment content type: {0}")]
    UnsupportedContentType(String),
    #[error("invalid storage key")]
    InvalidKey,
    #[error("blob not found on disk")]
    NotFound,
    #[error("storage I/O failure: {0}")]
    Io(String),
}

#[must_use]
pub fn normalize_content_type(raw: &str) -> String {
    raw.split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

pub fn validate_attachment_input(
    filename: &str,
    content_type: &str,
    bytes: &[u8],
) -> Result<String, StorageError> {
    if bytes.is_empty() || filename.trim().is_empty() {
        return Err(StorageError::EmptyFile);
    }
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(StorageError::FileTooLarge);
    }
    let normalized = normalize_content_type(content_type);
    if !ALLOWED_ATTACHMENT_CONTENT_TYPES.contains(&normalized.as_str()) {
        return Err(StorageError::UnsupportedContentType(normalized));
    }
    Ok(normalized)
}

#[must_use]
pub fn compute_md5_base64(bytes: &[u8]) -> String {
    let digest = Md5::digest(bytes);
    STANDARD.encode(digest)
}

#[must_use]
pub fn generate_blob_key() -> String {
    Uuid::new_v4().simple().to_string()
}

/// `ActiveStorage` `DiskService` stores objects at `<key[0..2]>/<key[2..4]>/<key>`.
pub fn sharded_blob_path(key: &str) -> Result<String, StorageError> {
    if key.len() < 4
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(StorageError::InvalidKey);
    }
    Ok(format!("{}/{}/{}", &key[0..2], &key[2..4], key))
}

#[derive(Debug)]
pub struct LocalBlobStore {
    root: PathBuf,
    store: LocalFileSystem,
}

impl LocalBlobStore {
    pub fn new(root: impl AsRef<Path>) -> Result<Self, StorageError> {
        let root_path = root.as_ref().to_path_buf();
        fs::create_dir_all(&root_path).map_err(|err| StorageError::Io(err.to_string()))?;
        let store = LocalFileSystem::new_with_prefix(&root_path)
            .map_err(|err| StorageError::Io(err.to_string()))?;
        Ok(Self {
            root: root_path,
            store,
        })
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub async fn put_sharded(&self, key: &str, bytes: Bytes) -> Result<String, StorageError> {
        let rel = sharded_blob_path(key)?;
        if let Some(parent) = self.root.join(&rel).parent() {
            fs::create_dir_all(parent).map_err(|err| StorageError::Io(err.to_string()))?;
        }
        let path = ObjectPath::from(rel.as_str());
        self.store
            .put(&path, PutPayload::from_bytes(bytes))
            .await
            .map_err(|err| StorageError::Io(err.to_string()))?;
        Ok(rel)
    }

    pub async fn get_compat(&self, key: &str) -> Result<Bytes, StorageError> {
        let sharded = sharded_blob_path(key)?;
        let sharded_path = ObjectPath::from(sharded.as_str());
        match self.store.get(&sharded_path).await {
            Ok(result) => return result.bytes().await.map_err(|err| StorageError::Io(err.to_string())),
            Err(ObjectStoreError::NotFound { .. }) => {}
            Err(err) => return Err(StorageError::Io(err.to_string())),
        }

        let flat_path = ObjectPath::from(key);
        match self.store.get(&flat_path).await {
            Ok(result) => result.bytes().await.map_err(|err| StorageError::Io(err.to_string())),
            Err(ObjectStoreError::NotFound { .. }) => Err(StorageError::NotFound),
            Err(err) => Err(StorageError::Io(err.to_string())),
        }
    }

    pub async fn delete_compat(&self, key: &str) -> Result<(), StorageError> {
        let sharded = sharded_blob_path(key)?;
        let sharded_path = ObjectPath::from(sharded.as_str());
        match self.store.delete(&sharded_path).await {
            Ok(()) | Err(ObjectStoreError::NotFound { .. }) => {}
            Err(err) => return Err(StorageError::Io(err.to_string())),
        }

        let flat_path = ObjectPath::from(key);
        match self.store.delete(&flat_path).await {
            Ok(()) | Err(ObjectStoreError::NotFound { .. }) => Ok(()),
            Err(err) => Err(StorageError::Io(err.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shards_keys_matching_rails_disk_service_and_computes_md5() {
        let key = "a1b2c3d4e5f6g7h8";
        assert_eq!(
            sharded_blob_path(key).expect("valid key"),
            "a1/b2/a1b2c3d4e5f6g7h8"
        );
        assert!(sharded_blob_path("../etc/passwd").is_err());
        assert_eq!(compute_md5_base64(b"hello"), "XUFAKrxLKna5cZ2REBfFkg==");
    }

    #[test]
    fn validates_mime_type_and_size_bounds() {
        assert!(matches!(
            validate_attachment_input("doc.pdf", "application/pdf", b"%PDF-1.4"),
            Ok(ref ct) if ct == "application/pdf"
        ));
        assert!(matches!(
            validate_attachment_input("script.sh", "application/x-sh", b"echo hi"),
            Err(StorageError::UnsupportedContentType(_))
        ));
        assert!(matches!(
            validate_attachment_input("empty.png", "image/png", b""),
            Err(StorageError::EmptyFile)
        ));
        let oversized = vec![0_u8; MAX_ATTACHMENT_BYTES + 1];
        assert!(matches!(
            validate_attachment_input("big.jpg", "image/jpeg", &oversized),
            Err(StorageError::FileTooLarge)
        ));
    }

    #[tokio::test]
    async fn stores_reads_and_deletes_sharded_and_flat_blobs() {
        let dir = std::env::temp_dir().join(format!("finance_fiscal_store_{}", Uuid::new_v4()));
        let store = LocalBlobStore::new(&dir).expect("init local store");

        let rel = store
            .put_sharded("abcd12345678", Bytes::from_static(b"receipt-bytes"))
            .await
            .expect("put sharded");
        assert_eq!(rel, "ab/cd/abcd12345678");
        assert!(dir.join("ab/cd/abcd12345678").is_file());

        let got = store.get_compat("abcd12345678").await.expect("get sharded");
        assert_eq!(got.as_ref(), b"receipt-bytes");

        // Flat Rails/legacy compatibility fallback
        fs::write(dir.join("flat98765432"), b"legacy-flat").expect("write flat");
        let got_flat = store.get_compat("flat98765432").await.expect("get flat");
        assert_eq!(got_flat.as_ref(), b"legacy-flat");

        store
            .delete_compat("abcd12345678")
            .await
            .expect("delete sharded");
        assert!(matches!(
            store.get_compat("abcd12345678").await,
            Err(StorageError::NotFound)
        ));

        let _ = fs::remove_dir_all(&dir);
    }
}
