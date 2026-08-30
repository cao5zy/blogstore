use std::sync::Arc;

use axum::Router;
use blogstore_core::rendering::TemplateEngine;
use blogstore_core::storage::StorageBackend;
use blogstore_core::storage::StorageError;
use moka::future::Cache;
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::SqlitePool;

use blogstore_server::create_app;

/// In-memory storage backend for tests (no MinIO needed).
pub struct MockStorage {
    data: std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>,
}

#[async_trait::async_trait]
impl StorageBackend for MockStorage {
    async fn put(&self, key: &str, data: &[u8], _content_type: &str) -> Result<(), StorageError> {
        let mut map = self.data.lock().unwrap();
        map.insert(key.to_string(), data.to_vec());
        Ok(())
    }

    async fn get(&self, key: &str) -> Result<(Vec<u8>, String), StorageError> {
        let map = self.data.lock().unwrap();
        match map.get(key) {
            Some(data) => Ok((data.clone(), "application/octet-stream".to_string())),
            None => Err(StorageError::NotFound(key.to_string())),
        }
    }

    async fn delete(&self, key: &str) -> Result<(), StorageError> {
        let mut map = self.data.lock().unwrap();
        map.remove(key);
        Ok(())
    }
}

impl MockStorage {
    pub fn new() -> Self {
        Self {
            data: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    #[allow(dead_code)]
    pub fn contains(&self, key: &str) -> bool {
        self.data.lock().unwrap().contains_key(key)
    }
}

/// Minimal test templates for the handlers.
fn test_templates() -> TemplateEngine {
    TemplateEngine::new(vec![
        (
            "base.html".to_string(),
            "<html><head><link rel=\"alternate\" type=\"application/atom+xml\" title=\"{{ base.site_name }}\" href=\"{{ base.base_url | safe }}/atom.xml\"></head><body>{% block content %}{% endblock %}</body></html>".to_string(),
        ),
        ("index.html".to_string(), "{% extends \"base.html\" %} {% block content %}Index {{ posts|length }} posts page {{ page }}{% endblock %}".to_string()),
        ("post.html".to_string(), "{% extends \"base.html\" %} {% block content %}{{ post.title }} 被打开 __BLOGSTORE_VIEWS__ 次{% endblock %}".to_string()),
        ("tag.html".to_string(), "{% extends \"base.html\" %} {% block content %}Tag: {{ tag_name }} {{ posts|length }} posts{% endblock %}".to_string()),
        ("archive.html".to_string(), "{% extends \"base.html\" %} {% block content %}Archive {{ posts|length }} posts{% endblock %}".to_string()),
    ])
}

/// Shared test state holding both the pool and the API key hash.
#[allow(dead_code)]
pub struct TestContext {
    pub pool: SqlitePool,
    pub api_key_hash: String,
    pub api_key: String,
    pub storage: Arc<MockStorage>,
}

/// Initialize a full test environment: DB + app state + router.
/// Returns `(Router, TestContext)` so tests can make requests.
pub async fn setup() -> (Router, TestContext) {
    setup_full(
        String::new(),
        None,
        blogstore_server::config::StaticSitesConfig::default(),
    )
    .await
}

/// Initialize a test environment with a custom base URL and optional public URL.
#[allow(dead_code)]
pub async fn setup_with_base_url_and_public_url(
    base_url: String,
    public_url: Option<String>,
) -> (Router, TestContext) {
    setup_full(
        base_url,
        public_url,
        blogstore_server::config::StaticSitesConfig::default(),
    )
    .await
}

/// Initialize a test environment with a custom static-sites configuration.
#[allow(dead_code)]
pub async fn setup_with_static_sites(
    static_sites: blogstore_server::config::StaticSitesConfig,
) -> (Router, TestContext) {
    setup_full(String::new(), None, static_sites).await
}

async fn setup_full(
    base_url: String,
    public_url: Option<String>,
    static_sites: blogstore_server::config::StaticSitesConfig,
) -> (Router, TestContext) {
    let pool = SqlitePoolOptions::new()
        .max_connections(3)
        .connect("sqlite::memory:")
        .await
        .expect("Failed to create in-memory pool");
    sqlx::query("PRAGMA foreign_keys=ON;")
        .execute(&pool)
        .await
        .unwrap();
    blogstore_core::db::init_db(&pool).await.unwrap();

    let api_key = "test-api-key-12345".to_string();
    let api_key_hash = blogstore_server::hash_api_key(&api_key);
    blogstore_core::db::seed_api_key(&pool, &api_key_hash, "test-key")
        .await
        .unwrap();

    let storage = Arc::new(MockStorage::new());
    let templates = test_templates();
    let html_cache: Cache<String, String> = Cache::builder().max_capacity(200).build();

    let state = Arc::new(blogstore_server::AppState {
        db: pool.clone(),
        storage: storage.clone(),
        templates,
        html_cache,
        base_url,
        public_url,
        site_name: "Test Blog".to_string(),
        site_description: "A test blog".to_string(),
        api_key_hash: api_key_hash.clone(),
        public_list: false,
        static_sites,
    });

    let app = create_app(state);

    let ctx = TestContext {
        pool,
        api_key_hash,
        api_key,
        storage,
    };

    (app, ctx)
}

/// Start the server on a random port and return the base URL.
pub async fn start_server(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("Failed to bind");
    let addr = listener.local_addr().unwrap();
    let base_url = format!("http://{}", addr);

    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    // Small delay to let the server start
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    base_url
}
