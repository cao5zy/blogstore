use async_trait::async_trait;
use aws_sdk_s3::config::Credentials;
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::{Client, Config};
use aws_sdk_s3::config::Region;
use tracing::info;

/// Abstract storage backend — swappable between MinIO, S3, etc.
#[async_trait]
pub trait StorageBackend: Send + Sync {
    /// Store a file, returns the object key on success.
    async fn put(&self, key: &str, data: &[u8], content_type: &str) -> Result<(), StorageError>;

    /// Retrieve a file's bytes and content type.
    async fn get(&self, key: &str) -> Result<(Vec<u8>, String), StorageError>;

    /// Delete a file.
    async fn delete(&self, key: &str) -> Result<(), StorageError>;
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("S3 operation failed: {0}")]
    S3(String),

    #[error("Object not found: {0}")]
    NotFound(String),

    #[error("Configuration error: {0}")]
    Config(String),
}

// ── MinIO / S3-compatible backend ─────────────────────────────

pub struct MinioBackend {
    client: Client,
    bucket: String,
}

impl MinioBackend {
    /// Create a new MinIO backend.
    ///
    /// `endpoint` — e.g. `http://localhost:9000`
    /// `region` — typically `us-east-1` for MinIO
    pub async fn new(
        endpoint: &str,
        region: &str,
        access_key: &str,
        secret_key: &str,
        bucket: &str,
    ) -> Result<Self, StorageError> {
        let credentials = Credentials::new(access_key, secret_key, None, None, "minio");

        let config = Config::builder()
            .endpoint_url(endpoint)
            .region(Region::new(region.to_string()))
            .credentials_provider(credentials)
            .force_path_style(true) // Required for MinIO compatibility
            .behavior_version_latest()
            .build();

        let client = Client::from_conf(config);

        // Ensure bucket exists.
        // NOTE: use the HTTP status code, not the error message, to detect a
        // missing bucket. Some S3-compatible servers (e.g. MinIO) respond to
        // HEAD bucket 404 with an empty body, so the SDK surfaces the error as
        // a generic "service error" whose Display contains no code we could
        // substring-match.
        match client
            .head_bucket()
            .bucket(bucket)
            .send()
            .await
        {
            Ok(_) => { /* bucket exists */ }
            Err(e) => {
                // `raw_response()` is `None` for transport-level failures
                // (DNS, connection refused, timeout), which are fatal anyway.
                let status = e.raw_response().map(|r| r.status().as_u16());
                if status == Some(404) {
                    info!("Creating bucket: {}", bucket);
                    client
                        .create_bucket()
                        .bucket(bucket)
                        .send()
                        .await
                        .map_err(|e| StorageError::S3(format!("Failed to create bucket: {e}")))?;
                } else {
                    return Err(StorageError::S3(format!(
                        "Failed to connect to object storage (head_bucket): HTTP {status:?}: {e}"
                    )));
                }
            }
        }

        info!("MinIO backend ready (bucket: {})", bucket);

        Ok(Self {
            client,
            bucket: bucket.to_string(),
        })
    }
}

#[async_trait]
impl StorageBackend for MinioBackend {
    async fn put(&self, key: &str, data: &[u8], content_type: &str) -> Result<(), StorageError> {
        let body = ByteStream::from(data.to_vec());

        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .body(body)
            .content_type(content_type)
            .send()
            .await
            .map_err(|e| StorageError::S3(format!("PutObject failed: {e}")))?;

        Ok(())
    }

    async fn get(&self, key: &str) -> Result<(Vec<u8>, String), StorageError> {
        let output = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(|e| {
                if e.to_string().contains("NoSuchKey") {
                    StorageError::NotFound(key.to_string())
                } else {
                    StorageError::S3(format!("GetObject failed: {e}"))
                }
            })?;

        let content_type = output
            .content_type()
            .unwrap_or("application/octet-stream")
            .to_string();

        let data = output
            .body
            .collect()
            .await
            .map_err(|e| StorageError::S3(format!("Read body failed: {e}")))?
            .into_bytes()
            .to_vec();

        Ok((data, content_type))
    }

    async fn delete(&self, key: &str) -> Result<(), StorageError> {
        self.client
            .delete_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(|e| StorageError::S3(format!("DeleteObject failed: {e}")))?;

        Ok(())
    }
}
