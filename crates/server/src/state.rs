use std::sync::Arc;

use blogstore_core::rendering::TemplateEngine;
use blogstore_core::storage::StorageBackend;
use moka::future::Cache;
use sqlx::SqlitePool;

use crate::config::StaticSitesConfig;

/// Shared application state available to all handlers.
pub struct AppState {
    pub db: SqlitePool,
    pub storage: Arc<dyn StorageBackend>,
    pub templates: TemplateEngine,
    /// URL-based HTML cache: path → rendered HTML
    pub html_cache: Cache<String, String>,
    pub base_url: String,
    /// Optional public origin for absolute URLs in feeds and sitemaps.
    pub public_url: Option<String>,
    pub site_name: String,
    pub site_description: String,
    /// SHA-256 hash of the configured API key (from config or env)
    pub api_key_hash: String,
    /// When true, `GET /api/posts` is public and always returns published posts only
    pub public_list: bool,
    /// Static site hosting settings
    pub static_sites: StaticSitesConfig,
}
