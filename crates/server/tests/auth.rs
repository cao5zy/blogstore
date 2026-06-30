mod common;

use common::{setup, start_server};

#[tokio::test]
async fn test_auth_missing_header() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // POST without Authorization header → 401
    let resp = client
        .post(format!("{}/api/posts", base))
        .json(&serde_json::json!({"title": "Test", "content": "test"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 401);
}

#[tokio::test]
async fn test_auth_invalid_key() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .post(format!("{}/api/posts", base))
        .header("Authorization", "Bearer invalid-key-!!!")
        .json(&serde_json::json!({"title": "Test", "content": "test"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 401);
}

#[tokio::test]
async fn test_auth_valid_key() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .get(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    // Even though the list returns 200 with empty data, with valid auth it should succeed
    assert!(resp.status().is_success());
}

#[tokio::test]
async fn test_auth_no_bearer_scheme() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .post(format!("{}/api/posts", base))
        .header("Authorization", ctx.api_key.clone())
        .json(&serde_json::json!({"title": "Test", "content": "test"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 401);
}

#[tokio::test]
async fn test_public_routes_do_not_need_auth() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Public routes should be accessible without auth
    let resp = client.get(format!("{}/", base)).send().await.unwrap();
    assert_eq!(resp.status(), 200);

    let resp = client
        .get(format!("{}/archive", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
}
