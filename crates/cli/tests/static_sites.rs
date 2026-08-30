use std::sync::Arc;

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
    Json, Router,
};
use blogstore_cli::client::BlogstoreClient;
use blogstore_core::models::UploadStaticSiteResponse;
use serde_json::{json, Value};
use tokio::sync::Mutex;

// ── Mock Server State ───────────────────────────────────────────

#[derive(Default)]
struct MockState {
    last_auth_header: Mutex<Option<String>>,
    last_content_type: Mutex<Option<String>>,
    last_body: Mutex<Vec<u8>>,
}

type SharedState = Arc<MockState>;

// ── Mock Handlers ───────────────────────────────────────────────

async fn mock_upload_static_site(
    State(state): State<SharedState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, StatusCode> {
    *state.last_auth_header.lock().await = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    *state.last_content_type.lock().await = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    *state.last_body.lock().await = body.to_vec();

    Ok(Json(json!({
        "id": "site-123",
        "url": "/sites/site-123/index.html",
        "entry": "index.html",
        "expires_at": "2024-01-08T00:00:00Z"
    })))
}

// ── Test Server Setup ───────────────────────────────────────────

fn test_app() -> (Router, SharedState) {
    let state = Arc::new(MockState::default());
    let app_state = Arc::clone(&state);
    let app = Router::new()
        .route("/api/static-sites", post(mock_upload_static_site))
        .with_state(app_state);
    (app, state)
}

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{}", addr)
}

// ── Helpers ─────────────────────────────────────────────────────

async fn body_contains(state: &SharedState, needle: &str) -> bool {
    let guard = state.last_body.lock().await;
    let body = String::from_utf8_lossy(&guard);
    body.contains(needle)
}

// ── Tests ───────────────────────────────────────────────────────

#[tokio::test]
async fn test_client_upload_static_site_success() {
    let (app, state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let data = b"PK\x03\x04fake-zip-bytes".to_vec();
    let resp: UploadStaticSiteResponse =
        client.upload_static_site(&data, None, None).await.unwrap();

    assert_eq!(resp.id, "site-123");
    assert_eq!(resp.url, "/sites/site-123/index.html");
    assert_eq!(resp.entry, "index.html");
    assert_eq!(resp.expires_at, "2024-01-08T00:00:00Z");

    let absolute_url = format!("{}{}", base_url, resp.url);
    assert_eq!(
        absolute_url,
        format!("{}/sites/site-123/index.html", base_url)
    );

    let header = state.last_auth_header.lock().await;
    assert_eq!(header.as_deref(), Some("Bearer test-key"));

    let content_type = state.last_content_type.lock().await;
    let ct = content_type.as_deref().unwrap_or("");
    assert!(
        ct.starts_with("multipart/form-data"),
        "content-type was: {}",
        ct
    );

    assert!(body_contains(&state, "Content-Disposition: form-data; name=\"file\"").await);
    assert!(body_contains(&state, "filename=\"site.zip\"").await);
    assert!(body_contains(&state, "PK\u{3}\u{4}fake-zip-bytes").await);
}

#[tokio::test]
async fn test_client_upload_static_site_with_base_url_prefix_in_response() {
    let (app, state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    // The real server returns a url that already contains the configured base_url prefix.
    // This test verifies the absolute URL construction logic used by the CLI command.
    let resp = client
        .upload_static_site(b"data", Some("index.html"), Some(7.0))
        .await
        .unwrap();

    let absolute_url = format!("{}{}", base_url, resp.url);
    assert_eq!(
        absolute_url,
        format!("{}/sites/site-123/index.html", base_url)
    );

    // When the server is deployed under a base_url path prefix, the response URL already
    // contains that prefix. The CLI's absolute_site_url uses only the origin of the
    // configured server URL, so the prefix must not be doubled.
    let base_with_prefix = format!("{}/blog", base_url);
    let resp_with_prefix = UploadStaticSiteResponse {
        id: "site-456".to_string(),
        url: "/blog/sites/site-456/index.html".to_string(),
        entry: "index.html".to_string(),
        expires_at: "2024-01-08T00:00:00Z".to_string(),
    };
    let expected = format!("{}/blog/sites/site-456/index.html", base_url);
    let actual = blogstore_cli::absolute_site_url(&base_with_prefix, &resp_with_prefix.url);
    assert_eq!(actual, expected);

    // Fields are present.
    assert!(body_contains(&state, "name=\"entry\"").await);
    assert!(body_contains(&state, "index.html").await);
    assert!(body_contains(&state, "name=\"retention_days\"").await);
    assert!(body_contains(&state, "7").await);
}

#[tokio::test]
async fn test_client_upload_static_site_optional_fields_absent_when_not_provided() {
    let (app, state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let _: UploadStaticSiteResponse = client
        .upload_static_site(b"data", None, None)
        .await
        .unwrap();

    let guard = state.last_body.lock().await;
    let body = String::from_utf8_lossy(&guard);
    assert!(!body.contains("name=\"entry\""));
    assert!(!body.contains("name=\"retention_days\""));
}

#[tokio::test]
async fn test_client_upload_static_site_entry_field_present() {
    let (app, state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let _: UploadStaticSiteResponse = client
        .upload_static_site(b"data", Some("home.html"), None)
        .await
        .unwrap();

    let guard = state.last_body.lock().await;
    let body = String::from_utf8_lossy(&guard);
    assert!(body.contains("name=\"entry\""));
    assert!(body.contains("home.html"));
    assert!(!body.contains("name=\"retention_days\""));
}

#[tokio::test]
async fn test_client_upload_static_site_retention_days_field_present() {
    let (app, state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let _: UploadStaticSiteResponse = client
        .upload_static_site(b"data", None, Some(30.0))
        .await
        .unwrap();

    let guard = state.last_body.lock().await;
    let body = String::from_utf8_lossy(&guard);
    assert!(!body.contains("name=\"entry\""));
    assert!(body.contains("name=\"retention_days\""));
    assert!(body.contains("30"));
}
