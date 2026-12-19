//! Object storage for media originals.
//!
//! A thin wrapper over `object_store` so the rest of the system only sees put/get/head/
//! delete on opaque keys. Implementations: S3-compatible (RustFS, MinIO, AWS, ...),
//! local filesystem (development) and in-memory (tests).
#![forbid(unsafe_code)]

use bytes::Bytes;
use object_store::aws::AmazonS3Builder;
use object_store::local::LocalFileSystem;
use object_store::memory::InMemory;
use object_store::path::Path;
use object_store::{ObjectStore, ObjectStoreExt, PutPayload};
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("object not found")]
    NotFound,
    #[error("storage configuration error: {0}")]
    Config(String),
    #[error("storage backend error: {0}")]
    Backend(String),
}

impl From<object_store::Error> for StorageError {
    fn from(e: object_store::Error) -> Self {
        match e {
            object_store::Error::NotFound { .. } => StorageError::NotFound,
            other => StorageError::Backend(other.to_string()),
        }
    }
}

/// Storage backend configuration.
#[derive(Debug, Clone)]
pub enum StorageConfig {
    S3 {
        endpoint: String,
        bucket: String,
        region: String,
        access_key: String,
        secret_key: String,
        allow_http: bool,
    },
    Filesystem {
        root: String,
    },
    Memory,
}

#[derive(Clone)]
pub struct Storage {
    inner: Arc<dyn ObjectStore>,
    backend: &'static str,
}

impl std::fmt::Debug for Storage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Storage")
            .field("backend", &self.backend)
            .finish()
    }
}

impl Storage {
    pub fn new(config: &StorageConfig) -> Result<Self, StorageError> {
        match config {
            StorageConfig::S3 {
                endpoint,
                bucket,
                region,
                access_key,
                secret_key,
                allow_http,
            } => {
                let s3 = AmazonS3Builder::new()
                    .with_endpoint(endpoint)
                    .with_bucket_name(bucket)
                    .with_region(region)
                    .with_access_key_id(access_key)
                    .with_secret_access_key(secret_key)
                    .with_allow_http(*allow_http)
                    .with_virtual_hosted_style_request(false)
                    .build()
                    .map_err(|e| StorageError::Config(e.to_string()))?;
                Ok(Self {
                    inner: Arc::new(s3),
                    backend: "s3",
                })
            }
            StorageConfig::Filesystem { root } => {
                std::fs::create_dir_all(root).map_err(|e| StorageError::Config(e.to_string()))?;
                let fs = LocalFileSystem::new_with_prefix(root)
                    .map_err(|e| StorageError::Config(e.to_string()))?;
                Ok(Self {
                    inner: Arc::new(fs),
                    backend: "filesystem",
                })
            }
            StorageConfig::Memory => Ok(Self::memory()),
        }
    }

    pub fn memory() -> Self {
        Self {
            inner: Arc::new(InMemory::new()),
            backend: "memory",
        }
    }

    pub fn backend(&self) -> &'static str {
        self.backend
    }

    pub async fn put(&self, key: &str, data: Bytes) -> Result<(), StorageError> {
        self.inner
            .put(&Path::from(key), PutPayload::from_bytes(data))
            .await?;
        Ok(())
    }

    pub async fn get(&self, key: &str) -> Result<Bytes, StorageError> {
        let r = self.inner.get(&Path::from(key)).await?;
        Ok(r.bytes().await?)
    }

    /// Size of the object, or `None` if it does not exist.
    pub async fn head(&self, key: &str) -> Result<Option<u64>, StorageError> {
        match self.inner.head(&Path::from(key)).await {
            Ok(meta) => Ok(Some(meta.size)),
            Err(object_store::Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn delete(&self, key: &str) -> Result<(), StorageError> {
        match self.inner.delete(&Path::from(key)).await {
            Ok(()) | Err(object_store::Error::NotFound { .. }) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    /// Readiness probe: a HEAD on a key that normally does not exist.
    pub async fn health(&self) -> Result<(), StorageError> {
        self.head(".epiccms-health").await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_roundtrip() {
        let s = Storage::memory();
        s.put("a/b.txt", Bytes::from_static(b"hello"))
            .await
            .unwrap();
        assert_eq!(s.head("a/b.txt").await.unwrap(), Some(5));
        assert_eq!(&s.get("a/b.txt").await.unwrap()[..], b"hello");
        s.delete("a/b.txt").await.unwrap();
        assert_eq!(s.head("a/b.txt").await.unwrap(), None);
        assert!(matches!(
            s.get("a/b.txt").await,
            Err(StorageError::NotFound)
        ));
        s.health().await.unwrap();
    }
}
