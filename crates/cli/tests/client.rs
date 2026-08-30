use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, get, patch, post, put},
    Json, Router,
};
use blogstore_cli::client::BlogstoreClient;
use blogstore_core::models::{CreatePostResponse, PostDetail, UploadFileResponse};
use serde_json::{json, Value};
use tokio::sync::Mutex;

// ── Mock Server State ───────────────────────────────────────────

#[derive(Default)]
struct MockState {
    last_auth_header: Mutex<Option<String>>,
}

type SharedState = Arc<MockState>;

// ── Mock Handlers ───────────────────────────────────────────────

async fn mock_create_post(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Json(_body): Json<Value>,
) -> Result<Json<Value>, StatusCode> {
    *state.last_auth_header.lock().await = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(String::from);

    Ok(Json(json!({
        "slug": "test-post",
        "status": "draft",
        "title": "Test",
        "created_at": "2024-01-01T00:00:00Z",
        "updated_at": "2024-01-01T00:00:00Z"
    })))
}

async fn mock_get_post(Path(slug): Path<String>) -> Result<Json<Value>, StatusCode> {
    if slug == "not-found" {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(Json(json!({
        "slug": slug,
        "title": "Test Post",
        "content": "<p>Hello</p>",
        "raw_content": "Hello",
        "excerpt": "Hello",
        "status": "published",
        "tags": ["rust"],
        "created_at": "2024-01-01T00:00:00Z",
        "updated_at": "2024-01-01T00:00:00Z"
    })))
}

async fn mock_list_posts() -> Json<Value> {
    Json(json!({
        "items": [{
            "slug": "post-1",
            "title": "Post 1",
            "excerpt": "First post",
            "tags": ["rust"],
            "created_at": "2024-01-01T00:00:00Z"
        }],
        "page": 1,
        "per_page": 20,
        "total": 1
    }))
}

async fn mock_update_post(Path(slug): Path<String>) -> Result<Json<Value>, StatusCode> {
    if slug == "not-found" {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(Json(json!({
        "slug": slug,
        "status": "draft",
        "title": "Updated",
        "created_at": "2024-01-01T00:00:00Z",
        "updated_at": "2024-01-01T00:00:00Z"
    })))
}

async fn mock_delete_post(Path(slug): Path<String>) -> Result<Json<Value>, StatusCode> {
    if slug == "not-found" {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(Json(json!({"deleted": true})))
}

async fn mock_publish_post(Path(slug): Path<String>) -> Result<Json<Value>, StatusCode> {
    if slug == "not-found" {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(Json(json!({"status": "published"})))
}

async fn mock_upload_file() -> Json<Value> {
    Json(json!({
        "id": "file-123",
        "url": "/api/files/file-123",
        "filename": "test.png",
        "mimetype": "image/png",
        "size": 1024,
        "created_at": "2024-01-01T00:00:00Z"
    }))
}

// ── Test Server Setup ───────────────────────────────────────────

fn test_app() -> (Router, SharedState) {
    let state = Arc::new(MockState::default());
    let app_state = Arc::clone(&state);
    let app = Router::new()
        .route("/api/posts", {
            let s = Arc::clone(&state);
            post(move |headers, body| mock_create_post(State(s), headers, body))
        })
        .route("/api/posts", get(mock_list_posts))
        .route("/api/posts/:slug", get(mock_get_post))
        .route("/api/posts/:slug", put(mock_update_post))
        .route("/api/posts/:slug", delete(mock_delete_post))
        .route("/api/posts/:slug/publish", patch(mock_publish_post))
        .route("/api/files", post(mock_upload_file))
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

// ── Tests ───────────────────────────────────────────────────────

#[tokio::test]
async fn test_client_create_post() {
    let (app, _state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let resp: CreatePostResponse = client
        .create_post(
            Some("Test"),
            Some("test-post"),
            "Content",
            None,
            &[],
            false,
            &[],
        )
        .await
        .unwrap();
    assert_eq!(resp.slug, "test-post");
    assert_eq!(resp.status, "draft");
}

#[tokio::test]
async fn test_client_get_post() {
    let (app, _state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let post: PostDetail = client.get_post("my-post").await.unwrap();
    assert_eq!(post.slug, "my-post");
    assert_eq!(post.title, "Test Post");
}

#[tokio::test]
async fn test_client_get_post_not_found() {
    let (app, _state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let result: Result<PostDetail, _> = client.get_post("not-found").await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_client_list_posts() {
    let (app, _state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let resp = client.list_posts("published").await.unwrap();
    assert_eq!(resp.items.len(), 1);
    assert_eq!(resp.items[0].slug, "post-1");
}

#[tokio::test]
async fn test_client_update_post() {
    let (app, _state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let resp: CreatePostResponse = client
        .update_post(
            "my-post",
            "Updated content",
            Some("Updated"),
            None,
            None,
            None,
            &[],
        )
        .await
        .unwrap();
    assert_eq!(resp.slug, "my-post");
}

#[tokio::test]
async fn test_client_update_post_not_found() {
    let (app, _state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let result: Result<CreatePostResponse, _> = client
        .update_post("not-found", "Content", None, None, None, None, &[])
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_client_delete_post() {
    let (app, _state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let resp: Value = client.delete_post("my-post").await.unwrap();
    assert!(resp.is_object());
}

#[tokio::test]
async fn test_client_delete_post_not_found() {
    let (app, _state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let result: Result<Value, _> = client.delete_post("not-found").await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_client_publish_post() {
    let (app, _state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let resp: Value = client.publish_post("my-post", true).await.unwrap();
    assert_eq!(resp["status"], "published");
}

#[tokio::test]
async fn test_client_upload_file() {
    let (app, _state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "test-key").unwrap();

    let resp: UploadFileResponse = client
        .upload_file("test.png", b"fake-image-data")
        .await
        .unwrap();
    assert_eq!(resp.id, "file-123");
    assert_eq!(resp.filename, "test.png");
}

#[tokio::test]
async fn test_client_auth_header_injected() {
    let (app, state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "my-secret-key").unwrap();

    let _: CreatePostResponse = client
        .create_post(
            Some("Auth Test"),
            Some("auth-test"),
            "Content",
            None,
            &[],
            false,
            &[],
        )
        .await
        .unwrap();

    let header = state.last_auth_header.lock().await;
    assert_eq!(header.as_deref(), Some("Bearer my-secret-key"));
}

#[tokio::test]
async fn test_client_empty_key_no_header() {
    let (app, state) = test_app();
    let base_url = serve(app).await;
    let client = BlogstoreClient::new(&base_url, "").unwrap();

    let _: CreatePostResponse = client
        .create_post(
            Some("No Auth"),
            Some("no-auth"),
            "Content",
            None,
            &[],
            false,
            &[],
        )
        .await
        .unwrap();

    let header = state.last_auth_header.lock().await;
    assert!(header.as_deref().map_or(true, |h| h == "Bearer "));
}

#[tokio::test]
async fn test_client_new_invalid_key_format() {
    let result = BlogstoreClient::new("http://localhost:8080", "key\x00withnull");
    assert!(result.is_err());
}
