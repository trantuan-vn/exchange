//! Sealed document files under `{KYC_STORE}/{venue_id}/{account_id}/{document_id}`.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::db::kyc::NewKycDocument;
use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::kyc::object::ObjectStore;
use crate::kyc::PiiKeys;
use crate::venue;

/// Disk for lab and local. Object storage for the prod overlay. Never both.
pub enum DocumentStore {
    Disk(PathBuf),
    Object(ObjectStore),
}

impl DocumentStore {
    pub fn from_env() -> Result<Self> {
        if ObjectStore::configured() {
            return Ok(Self::Object(ObjectStore::from_env()?));
        }
        Ok(Self::Disk(crate::kyc::store_root()?))
    }

    async fn write_new(&self, account_id: Uuid, document_id: Uuid, bytes: &[u8]) -> Result<()> {
        match self {
            Self::Disk(root) => {
                let path = document_path(root, venue::id(), account_id, document_id);
                write_private(&path, bytes).await.map_err(|error| {
                    ExchangeError::Internal(format!("write sealed document {document_id}: {error}"))
                })
            }
            Self::Object(store) => {
                store
                    .put_new(
                        &ObjectStore::key(venue::id(), account_id, document_id),
                        bytes,
                    )
                    .await
            }
        }
    }

    async fn read_bytes(&self, account_id: Uuid, document_id: Uuid) -> Result<Vec<u8>> {
        match self {
            Self::Disk(root) => {
                let path = document_path(root, venue::id(), account_id, document_id);
                tokio::fs::read(&path).await.map_err(|error| {
                    ExchangeError::Internal(format!("read sealed document {document_id}: {error}"))
                })
            }
            Self::Object(store) => {
                store
                    .get(&ObjectStore::key(venue::id(), account_id, document_id))
                    .await
            }
        }
    }

    async fn remove(&self, account_id: Uuid, document_id: Uuid) -> Result<()> {
        match self {
            Self::Disk(root) => {
                let path = document_path(root, venue::id(), account_id, document_id);
                let _ = tokio::fs::remove_file(&path).await;
                Ok(())
            }
            Self::Object(store) => {
                store
                    .delete(&ObjectStore::key(venue::id(), account_id, document_id))
                    .await
            }
        }
    }
}

pub const MAX_DOCUMENT_BYTES: usize = 8 * 1024 * 1024;

pub const DOCUMENT_KINDS: [&str; 6] = [
    "id_front",
    "id_back",
    "face",
    "passport",
    "registration",
    "resolution",
];

pub struct StoredDocument {
    pub id: Uuid,
    pub plaintext_sha256: [u8; 32],
}

/// Content type from magic bytes. The client's declared type is never trusted.
pub fn sniff_content_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if bytes.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else {
        None
    }
}

pub fn document_path(root: &Path, venue_id: &str, account_id: Uuid, document_id: Uuid) -> PathBuf {
    root.join(venue_id)
        .join(account_id.to_string())
        .join(document_id.to_string())
}

/// Validate, seal, write, then record. Nothing is stored when validation fails, and the
/// object is removed again if the database row cannot be written.
pub async fn store_document(
    db: &Db,
    keys: &PiiKeys,
    root: &Path,
    account_id: Uuid,
    kind: &str,
    bytes: &[u8],
) -> Result<StoredDocument> {
    store_in(
        db,
        keys,
        &DocumentStore::Disk(root.to_path_buf()),
        account_id,
        kind,
        bytes,
    )
    .await
}

pub async fn store_in(
    db: &Db,
    keys: &PiiKeys,
    store: &DocumentStore,
    account_id: Uuid,
    kind: &str,
    bytes: &[u8],
) -> Result<StoredDocument> {
    if !DOCUMENT_KINDS.contains(&kind) {
        return Err(ExchangeError::DocumentRejected);
    }
    if bytes.is_empty() || bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(ExchangeError::DocumentRejected);
    }
    let content_type = sniff_content_type(bytes).ok_or(ExchangeError::DocumentRejected)?;

    let id = Uuid::new_v4();
    let plaintext_sha256: [u8; 32] = Sha256::digest(bytes).into();
    let sealed = keys.seal(bytes)?;
    let sealed_sha256: [u8; 32] = Sha256::digest(&sealed).into();

    store.write_new(account_id, id, &sealed).await?;

    let record = NewKycDocument {
        id,
        account_id,
        kind,
        content_type,
        plaintext_sha256: &plaintext_sha256,
        sealed_sha256: &sealed_sha256,
        byte_length: bytes.len() as i32,
    };
    if let Err(error) = db.insert_kyc_document(&record).await {
        let _ = store.remove(account_id, id).await;
        return Err(error);
    }
    Ok(StoredDocument {
        id,
        plaintext_sha256,
    })
}

/// Read a sealed file back and open it. Staff tooling only; no customer route serves bytes.
pub async fn read_document(
    keys: &PiiKeys,
    root: &Path,
    account_id: Uuid,
    document_id: Uuid,
) -> Result<Vec<u8>> {
    read_in(
        keys,
        &DocumentStore::Disk(root.to_path_buf()),
        account_id,
        document_id,
    )
    .await
}

pub async fn read_in(
    keys: &PiiKeys,
    store: &DocumentStore,
    account_id: Uuid,
    document_id: Uuid,
) -> Result<Vec<u8>> {
    let sealed = store.read_bytes(account_id, document_id).await?;
    keys.open(&sealed)
}

/// Directories `0700` and the file `0600` on Unix. Elsewhere permissions are best effort.
async fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut dir = parent.to_path_buf();
            for _ in 0..2 {
                tokio::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).await?;
                if !dir.pop() {
                    break;
                }
            }
        }
    }
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(path).await?;
    file.write_all(bytes).await?;
    file.sync_all().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_bytes() {
        assert_eq!(
            sniff_content_type(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]),
            Some("image/jpeg")
        );
        assert_eq!(
            sniff_content_type(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]),
            Some("image/png")
        );
        assert_eq!(sniff_content_type(b"%PDF-1.7\n"), Some("application/pdf"));
        assert_eq!(sniff_content_type(b"GIF89a"), None);
        assert_eq!(sniff_content_type(b""), None);
        assert_eq!(sniff_content_type(&[0xFF, 0xD8]), None);
    }

    #[test]
    fn path_layout() {
        let account = Uuid::nil();
        let document = Uuid::from_u128(1);
        let path = document_path(Path::new("/store"), "vn", account, document);
        assert_eq!(
            path,
            Path::new("/store")
                .join("vn")
                .join(account.to_string())
                .join(document.to_string())
        );
    }
}
