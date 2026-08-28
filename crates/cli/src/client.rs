use blogstore_core::models::*;
use reqwest::header::{HeaderValue, AUTHORIZATION};
use serde::de::DeserializeOwned;

/// HTTP client for the BlogStore server API.
pub struct BlogstoreClient {
    client: reqwest::Client,
    base_url: String,
}

impl BlogstoreClient {
    /// Create a new client.
    ///
    /// `base_url` — the server's base URL, e.g. `http://localhost:8080` or `http://localhost:8080/blog`
    pub fn new(base_url: &str, api_key: &str) -> Result<Self, anyhow::Error> {
        let mut headers = reqwest::header::HeaderMap::new();
        if !api_key.is_empty() {
            let auth_value = format!("Bearer {}", api_key);
            headers.insert(
                AUTHORIZATION,
                HeaderValue::from_str(&auth_value)
                    .map_err(|e| anyhow::anyhow!("Invalid API key format: {e}"))?,
            );
        }

        let client = reqwest::Client::builder()
            .default_headers(headers)
            .build()?;

        let base_url = base_url.trim_end_matches('/').to_string();

        Ok(Self { client, base_url })
    }

    // ── Posts ──────────────────────────────────────────────────

    /// Create a new post.
    pub async fn create_post(
        &self,
        title: Option<&str>,
        slug: Option<&str>,
        content: &str,
        excerpt: Option<&str>,
        tags: &[String],
        draft: bool,
        file_ids: &[String],
    ) -> Result<CreatePostResponse, anyhow::Error> {
        #[derive(serde::Serialize)]
        struct Body<'a> {
            title: Option<&'a str>,
            slug: Option<&'a str>,
            content: &'a str,
            excerpt: Option<&'a str>,
            tags: &'a [String],
            draft: bool,
            file_ids: &'a [String],
        }

        let body = Body {
            title,
            slug,
            content,
            excerpt,
            tags,
            draft,
            file_ids,
        };

        let resp = self
            .client
            .post(format!("{}/api/posts", self.base_url))
            .json(&body)
            .send()
            .await?;

        Self::handle_response(resp).await
    }

    /// Update an existing post.
    pub async fn update_post(
        &self,
        slug: &str,
        content: &str,
        title: Option<&str>,
        excerpt: Option<&str>,
        tags: Option<&[String]>,
        draft: Option<bool>,
        file_ids: &[String],
    ) -> Result<CreatePostResponse, anyhow::Error> {
        #[derive(serde::Serialize)]
        struct Body<'a> {
            title: Option<&'a str>,
            content: &'a str,
            excerpt: Option<&'a str>,
            tags: Option<&'a [String]>,
            draft: Option<bool>,
            file_ids: &'a [String],
        }

        let body = Body {
            title,
            content,
            excerpt,
            tags,
            draft,
            file_ids,
        };

        let resp = self
            .client
            .put(format!("{}/api/posts/{}", self.base_url, slug))
            .json(&body)
            .send()
            .await?;

        Self::handle_response(resp).await
    }

    /// Publish or unpublish a post.
    pub async fn publish_post(
        &self,
        slug: &str,
        publish: bool,
    ) -> Result<serde_json::Value, anyhow::Error> {
        #[derive(serde::Serialize)]
        struct Body {
            publish: bool,
        }

        let resp = self
            .client
            .patch(format!("{}/api/posts/{}/publish", self.base_url, slug))
            .json(&Body { publish })
            .send()
            .await?;

        Self::handle_response(resp).await
    }

    /// Delete a post.
    pub async fn delete_post(&self, slug: &str) -> Result<serde_json::Value, anyhow::Error> {
        let resp = self
            .client
            .delete(format!("{}/api/posts/{}", self.base_url, slug))
            .send()
            .await?;

        Self::handle_response(resp).await
    }

    /// List posts.
    pub async fn list_posts(
        &self,
        status: &str,
    ) -> Result<PaginatedResponse<PostSummary>, anyhow::Error> {
        let resp = self
            .client
            .get(format!(
                "{}/api/posts?status={}",
                self.base_url, status
            ))
            .send()
            .await?;

        Self::handle_response(resp).await
    }

    /// Get a single post.
    pub async fn get_post(
        &self,
        slug: &str,
    ) -> Result<PostDetail, anyhow::Error> {
        let resp = self
            .client
            .get(format!("{}/api/posts/{}", self.base_url, slug))
            .send()
            .await?;

        Self::handle_response(resp).await
    }

    // ── Files ──────────────────────────────────────────────────

    /// Upload a file, returns the file metadata.
    pub async fn upload_file(
        &self,
        filename: &str,
        data: &[u8],
    ) -> Result<UploadFileResponse, anyhow::Error> {
        use base64::Engine;

        let encoded = base64::engine::general_purpose::STANDARD.encode(data);
        let mimetype = mime_guess::from_path(filename)
            .first_or_octet_stream()
            .to_string();

        #[derive(serde::Serialize)]
        struct Body {
            filename: String,
            data: String,
            mimetype: String,
        }

        let body = Body {
            filename: filename.to_string(),
            data: encoded,
            mimetype,
        };

        let resp = self
            .client
            .post(format!("{}/api/files", self.base_url))
            .json(&body)
            .send()
            .await?;

        Self::handle_response(resp).await
    }

    /// Upload a static site as a zip archive.
    pub async fn upload_static_site(
        &self,
        data: &[u8],
        entry: Option<&str>,
        retention_days: Option<f64>,
    ) -> Result<UploadStaticSiteResponse, anyhow::Error> {
        let file_part = reqwest::multipart::Part::bytes(data.to_vec())
            .file_name("site.zip")
            .mime_str("application/zip")?;

        let mut form = reqwest::multipart::Form::new().part("file", file_part);
        if let Some(entry) = entry {
            form = form.text("entry", entry.to_string());
        }
        if let Some(days) = retention_days {
            form = form.text("retention_days", days.to_string());
        }

        let resp = self
            .client
            .post(format!("{}/api/static-sites", self.base_url))
            .multipart(form)
            .send()
            .await?;

        Self::handle_response(resp).await
    }

    // ── Helpers ────────────────────────────────────────────────

    async fn handle_response<T: DeserializeOwned>(
        resp: reqwest::Response,
    ) -> Result<T, anyhow::Error> {
        let status = resp.status();
        if status.is_success() {
            Ok(resp.json().await?)
        } else {
            let body = resp.text().await.unwrap_or_default();
            Err(anyhow::anyhow!("API error ({}): {}", status.as_u16(), body))
        }
    }
}
