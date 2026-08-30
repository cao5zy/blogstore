use serde::{Deserialize, Serialize};

// ── Core domain types ──────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Post {
    pub id: String,
    pub slug: String,
    pub title: String,
    /// Raw Markdown content (without frontmatter)
    pub content: String,
    /// Auto-generated excerpt (first ~150 chars)
    pub excerpt: String,
    /// "draft" | "published"
    pub status: String,
    /// ISO 8601
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRecord {
    pub id: String,
    pub filename: String,
    pub mimetype: String,
    pub size: i64,
    /// MinIO object key: /files/{uuid}/{filename}
    pub object_key: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKey {
    pub id: String,
    pub key_hash: String,
    pub name: String,
    pub enabled: bool,
    pub created_at: String,
}

// ── Frontmatter (parsed from YAML in .md files) ────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Frontmatter {
    pub title: Option<String>,
    pub slug: Option<String>,
    pub aliases: Option<Vec<String>>,
    pub tags: Option<Vec<String>>,
    pub date: Option<String>,
    pub excerpt: Option<String>,
    pub draft: Option<bool>,
}

// ── API request / response types ───────────────────────────────

#[derive(Debug, Deserialize)]
pub struct PaginationParams {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PaginatedResponse<T> {
    pub items: Vec<T>,
    pub page: i64,
    pub per_page: i64,
    pub total: i64,
}

#[derive(Debug, Serialize)]
pub struct ApiError {
    pub error: String,
    pub message: String,
}

impl ApiError {
    pub fn new(error: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            message: message.into(),
        }
    }
}

/// Summary returned in list endpoints
#[derive(Debug, Serialize, Deserialize)]
pub struct PostSummary {
    pub slug: String,
    pub title: String,
    pub excerpt: String,
    pub tags: Vec<String>,
    pub created_at: String,
}

/// Detail returned in single-post endpoint (content is HTML-rendered)
#[derive(Debug, Serialize, Deserialize)]
pub struct PostDetail {
    pub slug: String,
    pub title: String,
    /// HTML-rendered content (for display)
    pub content: String,
    /// Raw Markdown content (for CLI)
    pub raw_content: String,
    pub excerpt: String,
    pub status: String,
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    /// View count (incremented on each public page view; read-only via API)
    #[serde(default)]
    pub views: i64,
}

/// Response from create post endpoint
#[derive(Debug, Serialize, Deserialize)]
pub struct CreatePostResponse {
    pub slug: String,
    pub title: String,
    pub status: String,
}

/// Response from upload file endpoint
#[derive(Debug, Serialize, Deserialize)]
pub struct UploadFileResponse {
    pub id: String,
    pub filename: String,
    pub size: i64,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticSite {
    pub id: String,
    pub entry: String,
    pub created_at: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticSiteFile {
    pub site_id: String,
    pub relative_path: String,
    pub object_key: String,
    pub size: i64,
    pub mimetype: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadStaticSiteResponse {
    pub id: String,
    pub url: String,
    pub entry: String,
    pub expires_at: String,
}

// ── Tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── Post serialization ──────────────────────────────────────────

    #[test]
    fn test_post_serialize_deserialize() {
        let post = Post {
            id: "123".to_string(),
            slug: "hello-world".to_string(),
            title: "Hello World".to_string(),
            content: "# Hello".to_string(),
            excerpt: "A greeting".to_string(),
            status: "published".to_string(),
            created_at: "2024-01-01T00:00:00Z".to_string(),
            updated_at: "2024-01-02T00:00:00Z".to_string(),
        };
        let json = serde_json::to_string(&post).unwrap();
        let deserialized: Post = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.id, post.id);
        assert_eq!(deserialized.slug, post.slug);
        assert_eq!(deserialized.title, post.title);
        assert_eq!(deserialized.status, post.status);
    }

    #[test]
    fn test_post_default_status() {
        let post = Post {
            status: "draft".to_string(),
            ..create_test_post()
        };
        assert_eq!(post.status, "draft");
    }

    // ── Tag serialization ───────────────────────────────────────────

    #[test]
    fn test_tag_round_trip() {
        let tag = Tag {
            id: "t1".to_string(),
            name: "Rust".to_string(),
            slug: "rust".to_string(),
        };
        let json = serde_json::to_string(&tag).unwrap();
        let deserialized: Tag = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.name, "Rust");
        assert_eq!(deserialized.slug, "rust");
    }

    // ── FileRecord serialization ────────────────────────────────────

    #[test]
    fn test_file_record_round_trip() {
        let file = FileRecord {
            id: "f1".to_string(),
            filename: "photo.png".to_string(),
            mimetype: "image/png".to_string(),
            size: 1024,
            object_key: "/files/uuid/photo.png".to_string(),
            created_at: "2024-01-01T00:00:00Z".to_string(),
        };
        let json = serde_json::to_string(&file).unwrap();
        let deserialized: FileRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.id, "f1");
        assert_eq!(deserialized.size, 1024);
    }

    // ── Frontmatter ─────────────────────────────────────────────────

    #[test]
    fn test_frontmatter_default() {
        let fm = Frontmatter::default();
        assert!(fm.title.is_none());
        assert!(fm.slug.is_none());
        assert!(fm.tags.is_none());
        assert!(fm.draft.is_none());
    }

    #[test]
    fn test_frontmatter_serde() {
        let yaml = r#"
title: My Post
slug: my-post
draft: true
tags:
  - rust
  - blog
"#;
        let fm: Frontmatter = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(fm.title.unwrap(), "My Post");
        assert_eq!(fm.tags.unwrap(), vec!["rust", "blog"]);
        assert!(fm.draft.unwrap());
    }

    // ── PaginatedResponse ───────────────────────────────────────────

    #[test]
    fn test_paginated_response_empty() {
        let resp: PaginatedResponse<String> = PaginatedResponse {
            items: vec![],
            page: 1,
            per_page: 20,
            total: 0,
        };
        assert!(resp.items.is_empty());
        assert_eq!(resp.page, 1);
        assert_eq!(resp.total, 0);
    }

    #[test]
    fn test_paginated_response_serialize() {
        let resp = PaginatedResponse {
            items: vec!["a".to_string()],
            page: 1,
            per_page: 10,
            total: 1,
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"items\""));
        assert!(json.contains("\"page\":1"));
        assert!(json.contains("\"total\":1"));
    }

    // ── ApiError ────────────────────────────────────────────────────

    #[test]
    fn test_api_error_new() {
        let err = ApiError::new("not_found", "Post not found");
        assert_eq!(err.error, "not_found");
        assert_eq!(err.message, "Post not found");
    }

    #[test]
    fn test_api_error_serialize() {
        let err = ApiError::new("bad_request", "invalid data");
        let json = serde_json::to_string(&err).unwrap();
        assert!(json.contains("bad_request"));
        assert!(json.contains("invalid data"));
    }

    // ── PostSummary ─────────────────────────────────────────────────

    #[test]
    fn test_post_summary_round_trip() {
        let summary = PostSummary {
            slug: "test".to_string(),
            title: "Test".to_string(),
            excerpt: "Excerpt".to_string(),
            tags: vec!["tag1".to_string()],
            created_at: "2024-01-01T00:00:00Z".to_string(),
        };
        let json = serde_json::to_string(&summary).unwrap();
        let deserialized: PostSummary = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.tags.len(), 1);
    }

    // ── PostDetail ──────────────────────────────────────────────────

    #[test]
    fn test_post_detail_round_trip() {
        let detail = PostDetail {
            slug: "test".to_string(),
            title: "Test".to_string(),
            content: "<p>Hello</p>".to_string(),
            raw_content: "# Hello".to_string(),
            excerpt: "Excerpt".to_string(),
            status: "published".to_string(),
            tags: vec![],
            created_at: "2024-01-01T00:00:00Z".to_string(),
            updated_at: "2024-01-01T00:00:00Z".to_string(),
            views: 42,
        };
        let json = serde_json::to_string(&detail).unwrap();
        assert!(json.contains("<p>Hello</p>"));
        assert!(json.contains("# Hello"));
        assert!(json.contains("\"views\":42"));
    }

    #[test]
    fn test_post_detail_with_views_round_trip() {
        let detail = PostDetail {
            slug: "views-test".to_string(),
            title: "Views Test".to_string(),
            content: "<p>Body</p>".to_string(),
            raw_content: "# Body".to_string(),
            excerpt: "Excerpt".to_string(),
            status: "published".to_string(),
            tags: vec!["rust".to_string()],
            created_at: "2024-01-01T00:00:00Z".to_string(),
            updated_at: "2024-01-01T00:00:00Z".to_string(),
            views: 7,
        };
        let json = serde_json::to_string(&detail).unwrap();
        let deserialized: PostDetail = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.views, 7);
        assert_eq!(deserialized.slug, "views-test");
    }

    #[test]
    fn test_post_detail_legacy_json_without_views() {
        // Old JSON payloads have no `views` field; #[serde(default)] must fill it with 0.
        let json = r##"{
            "slug": "legacy",
            "title": "Legacy",
            "content": "<p>Hi</p>",
            "raw_content": "# Hi",
            "excerpt": "Excerpt",
            "status": "published",
            "tags": [],
            "created_at": "2024-01-01T00:00:00Z",
            "updated_at": "2024-01-01T00:00:00Z"
        }"##;
        let deserialized: PostDetail = serde_json::from_str(json).unwrap();
        assert_eq!(deserialized.views, 0);
        assert_eq!(deserialized.slug, "legacy");
    }

    // ── UploadFileResponse ──────────────────────────────────────────

    #[test]
    fn test_upload_file_response() {
        let resp = UploadFileResponse {
            id: "f1".to_string(),
            filename: "img.png".to_string(),
            size: 2048,
            url: "/api/files/f1".to_string(),
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"id\":\"f1\""));
        assert!(json.contains("\"size\":2048"));
    }

    // ── StaticSite / StaticSiteFile ────────────────────────────────

    #[test]
    fn test_static_site_round_trip() {
        let site = StaticSite {
            id: "s1".to_string(),
            entry: "index.html".to_string(),
            created_at: "2024-01-01T00:00:00Z".to_string(),
            expires_at: "2024-01-08T00:00:00Z".to_string(),
        };
        let json = serde_json::to_string(&site).unwrap();
        let deserialized: StaticSite = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.id, "s1");
        assert_eq!(deserialized.entry, "index.html");
    }

    #[test]
    fn test_static_site_file_round_trip() {
        let file = StaticSiteFile {
            site_id: "s1".to_string(),
            relative_path: "js/app.js".to_string(),
            object_key: "/sites/s1/js/app.js".to_string(),
            size: 512,
            mimetype: "application/javascript".to_string(),
        };
        let json = serde_json::to_string(&file).unwrap();
        let deserialized: StaticSiteFile = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.site_id, "s1");
        assert_eq!(deserialized.relative_path, "js/app.js");
        assert_eq!(deserialized.size, 512);
    }

    #[test]
    fn test_upload_static_site_response_round_trip() {
        let resp = UploadStaticSiteResponse {
            id: "s1".to_string(),
            url: "/sites/s1/index.html".to_string(),
            entry: "index.html".to_string(),
            expires_at: "2024-01-08T00:00:00Z".to_string(),
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"id\":\"s1\""));
        assert!(json.contains("\"entry\":\"index.html\""));
        let deserialized: UploadStaticSiteResponse = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.url, "/sites/s1/index.html");
    }

    // ── PaginationParams ────────────────────────────────────────────

    #[test]
    fn test_pagination_params_default() {
        let params: PaginationParams = serde_json::from_str("{}").unwrap();
        assert!(params.page.is_none());
        assert!(params.per_page.is_none());
    }

    #[test]
    fn test_pagination_params_with_values() {
        let params: PaginationParams =
            serde_json::from_str(r#"{"page": 2, "per_page": 50}"#).unwrap();
        assert_eq!(params.page.unwrap(), 2);
        assert_eq!(params.per_page.unwrap(), 50);
    }

    // ── Helpers ─────────────────────────────────────────────────────

    fn create_test_post() -> Post {
        Post {
            id: "test-id".to_string(),
            slug: "test-slug".to_string(),
            title: "Test Title".to_string(),
            content: "# Content".to_string(),
            excerpt: "Excerpt".to_string(),
            status: "published".to_string(),
            created_at: "2024-01-01T00:00:00Z".to_string(),
            updated_at: "2024-01-01T00:00:00Z".to_string(),
        }
    }
}
