//! Storage abstraction for files larger than reasonable to put in a row store.
//!
//! Ships with `LocalBlobStore` (writes to `./{root}/{object}`); `gcs` and
//! `s3` features are placeholders for production adapters that will land
//! behind those flags. `signed_put_url` returns `None` in `LocalBlobStore`
//! so callers should branch on it rather than assume signed URLs always work.

use async_trait::async_trait;
use std::path::PathBuf;
use thiserror::Error;
use tokio::fs;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Error)]
pub enum BlobError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("backend: {0}")]
    Backend(String),
}

#[async_trait]
pub trait BlobStore: Send + Sync {
    /// Logical bucket name reported back in upload responses. For
    /// `LocalBlobStore` this is `"local"`; for GCS it'd be e.g.
    /// `"gs://merk-prod-assets"`.
    fn bucket(&self) -> &str;

    /// Persist `data` at `object`. Overwrites if it exists. Returns the
    /// byte length actually written.
    async fn put(&self, object: &str, data: &[u8]) -> Result<u64, BlobError>;

    async fn get(&self, object: &str) -> Result<Vec<u8>, BlobError>;

    async fn delete(&self, object: &str) -> Result<(), BlobError>;

    /// Best-effort signed-URL stub. `LocalBlobStore` returns `None` (callers
    /// should fall back to a REST upload path); production adapters return
    /// a V4-signed URL valid for `ttl_secs`.
    async fn signed_put_url(
        &self,
        _object: &str,
        _ttl_secs: u32,
    ) -> Result<Option<String>, BlobError> {
        Ok(None)
    }
}

pub struct LocalBlobStore {
    root: PathBuf,
}

impl LocalBlobStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn path_for(&self, object: &str) -> PathBuf {
        self.root.join(object)
    }
}

#[async_trait]
impl BlobStore for LocalBlobStore {
    fn bucket(&self) -> &str {
        "local"
    }

    async fn put(&self, object: &str, data: &[u8]) -> Result<u64, BlobError> {
        let path = self.path_for(object);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await?;
        }
        let mut f = fs::File::create(&path).await?;
        f.write_all(data).await?;
        f.flush().await?;
        Ok(data.len() as u64)
    }

    async fn get(&self, object: &str) -> Result<Vec<u8>, BlobError> {
        let path = self.path_for(object);
        match fs::read(&path).await {
            Ok(bytes) => Ok(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(BlobError::NotFound(object.to_string()))
            }
            Err(e) => Err(e.into()),
        }
    }

    async fn delete(&self, object: &str) -> Result<(), BlobError> {
        let path = self.path_for(object);
        match fs::remove_file(&path).await {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(feature = "gcs")]
pub mod gcs {
    //! GCS adapter — not yet implemented. Track in §11 of the api plan.
}

#[cfg(feature = "s3")]
pub mod s3 {
    //! S3 adapter — not yet implemented.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn put_get_delete_roundtrip() {
        let dir = tempfile_dir();
        let store = LocalBlobStore::new(&dir);
        store.put("foo/bar.txt", b"hello").await.unwrap();
        let bytes = store.get("foo/bar.txt").await.unwrap();
        assert_eq!(bytes, b"hello");
        store.delete("foo/bar.txt").await.unwrap();
        assert!(matches!(
            store.get("foo/bar.txt").await,
            Err(BlobError::NotFound(_))
        ));
    }

    fn tempfile_dir() -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "merk-blob-store-test-{}",
            chrono_timestamp_for_test()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn chrono_timestamp_for_test() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }
}
