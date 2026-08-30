use std::sync::Arc;
use std::time::Duration;

use moka::future::Cache;
use sqlx::sqlite::SqlitePoolOptions;
use tracing::info;

use blogstore_core::rendering::TemplateEngine;
use blogstore_core::storage::MinioBackend;
use blogstore_server::config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // ── Logging ─────────────────────────────────────────────────
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    // ── Config ──────────────────────────────────────────────────
    let mut config = Config::load();
    config.site.normalize_public_url();
    if let Err(errors) = config.validate() {
        for err in &errors {
            tracing::error!("Configuration error: {err}");
        }
        anyhow::bail!("Configuration validation failed: {}", errors.join("; "));
    }
    let base_url = config.server.base_url.trim_end_matches('/').to_string();
    info!("Base URL: {:?}", base_url);
    match config.site.public_url.as_deref() {
        Some(url) => info!("Public URL: {url}"),
        None => tracing::warn!(
            "site.public_url is not configured; Atom feed and sitemap will use path-absolute URLs"
        ),
    }

    // ── SQLite ──────────────────────────────────────────────────
    let db_path = &config.database.path;
    if let Some(parent) = std::path::Path::new(db_path).parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&format!("sqlite://{}?mode=rwc", db_path))
        .await?;

    sqlx::query("PRAGMA journal_mode=WAL;")
        .execute(&pool)
        .await?;
    sqlx::query("PRAGMA foreign_keys=ON;")
        .execute(&pool)
        .await?;
    blogstore_core::db::init_db(&pool).await?;

    // ── Storage (MinIO) ─────────────────────────────────────────
    let storage: Arc<dyn blogstore_core::storage::StorageBackend> = match &config.minio.endpoint {
        Some(endpoint) => {
            let bucket = config.minio.bucket.as_deref().unwrap_or("blog-files");
            let access_key = config.minio.access_key.as_deref().unwrap_or("minioadmin");
            let secret_key = config.minio.secret_key.as_deref().unwrap_or("minioadmin");
            info!("Connecting to MinIO: {}", endpoint);
            Arc::new(
                MinioBackend::new(endpoint, &config.minio.region, access_key, secret_key, bucket)
                    .await?,
            )
        }
        None => anyhow::bail!(
            "MinIO endpoint not configured. Set [minio] section in blogstore.toml or BLOGSTORE_MINIO_ENDPOINT env var."
        ),
    };

    // ── Templates ───────────────────────────────────────────────
    let templates = TemplateEngine::new(load_templates());

    // ── Cache ───────────────────────────────────────────────────
    let html_cache: Cache<String, String> = Cache::builder()
        .max_capacity(config.cache.max_capacity)
        .time_to_live(Duration::from_secs(config.cache.ttl_seconds))
        .build();

    // ── API Key ─────────────────────────────────────────────────
    let api_key_hash = match &config.auth.api_key {
        Some(key) => {
            let hash = blogstore_server::hash_api_key(key);
            blogstore_core::db::seed_api_key(&pool, &hash, "default").await?;
            hash
        }
        None => {
            info!("No API key configured. Write operations will fail until BLOGSTORE_AUTH_API_KEY is set.");
            String::new()
        }
    };

    // ── Build state ─────────────────────────────────────────────
    let state = Arc::new(blogstore_server::AppState {
        db: pool,
        storage,
        templates,
        html_cache,
        base_url: base_url.clone(),
        public_url: config.site.public_url,
        site_name: config.site.name,
        site_description: config.site.description,
        api_key_hash,
        public_list: config.auth.public_list,
        static_sites: config.static_sites,
    });

    let app = blogstore_server::create_app(state);

    // ── Server ──────────────────────────────────────────────────
    let addr = format!("{}:{}", config.server.host, config.server.port);
    info!("Starting server on {}", addr);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

/// Load all embedded templates as owned strings.
fn load_templates() -> Vec<(String, String)> {
    use rust_embed::RustEmbed;

    #[derive(RustEmbed)]
    #[folder = "templates"]
    struct Templates;

    Templates::iter()
        .map(|name| {
            let content = Templates::get(&name).unwrap();
            let text = String::from_utf8(content.data.to_vec()).unwrap();
            (name.to_string(), text)
        })
        .collect()
}
