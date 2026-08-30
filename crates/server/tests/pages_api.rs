mod common;

use base64::Engine;
use common::{setup, start_server};

#[tokio::test]
async fn test_index_page() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create a published post
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Hello World",
            "content": "# Hello"
        }))
        .send()
        .await
        .unwrap();

    // Index page should show it
    let resp = client.get(format!("{}/", base)).send().await.unwrap();
    assert_eq!(resp.status(), 200);
    let html = resp.text().await.unwrap();
    assert!(html.contains("Index"));
    assert!(html.contains("1 posts"));
    assert!(html.contains("page 1"));
}

#[tokio::test]
async fn test_index_page_empty() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client.get(format!("{}/", base)).send().await.unwrap();
    assert_eq!(resp.status(), 200);
    let html = resp.text().await.unwrap();
    assert!(html.contains("0 posts"));
}

#[tokio::test]
async fn test_post_page() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create and publish a post
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Page Test",
            "slug": "page-test",
            "content": "# Page Content"
        }))
        .send()
        .await
        .unwrap();

    // Access the page
    let resp = client
        .get(format!("{}/posts/page-test", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let html = resp.text().await.unwrap();
    assert!(html.contains("Page Test"));
}

#[tokio::test]
async fn test_post_page_draft_is_404() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create a draft
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Draft",
            "slug": "draft-post",
            "content": "# Draft",
            "draft": true
        }))
        .send()
        .await
        .unwrap();

    // Draft should not be publicly visible
    let resp = client
        .get(format!("{}/posts/draft-post", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
}

#[tokio::test]
async fn test_post_page_view_counter() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create and publish a post
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Views Test",
            "slug": "views-test",
            "content": "# Views"
        }))
        .send()
        .await
        .unwrap();

    // First visit: count = 1
    let resp = client
        .get(format!("{}/posts/views-test", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let html = resp.text().await.unwrap();
    assert!(
        html.contains("被打开 1 次"),
        "first visit should show 1 view, got: {html}"
    );

    // Second visit (HTML cache hit): the counter must still grow to 2
    let resp = client
        .get(format!("{}/posts/views-test", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let html = resp.text().await.unwrap();
    assert!(
        html.contains("被打开 2 次"),
        "second visit should show 2 views (cache hit still counts), got: {html}"
    );
}

#[tokio::test]
async fn test_post_page_draft_not_counted() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create a draft
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Draft Views",
            "slug": "draft-views",
            "content": "# Draft",
            "draft": true
        }))
        .send()
        .await
        .unwrap();

    // Draft page is 404 and must not be counted
    let resp = client
        .get(format!("{}/posts/draft-views", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);

    // Views remain 0 via the management API
    let resp = client
        .get(format!("{}/api/posts/draft-views", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["views"], 0);
}

#[tokio::test]
async fn test_post_page_not_found() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .get(format!("{}/posts/nonexistent", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
}

#[tokio::test]
async fn test_tag_page() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create a post with tags
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Rust Post",
            "slug": "rust-post",
            "content": "# Rust",
            "tags": ["rust"]
        }))
        .send()
        .await
        .unwrap();

    // Tag page
    let resp = client
        .get(format!("{}/tags/rust", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let html = resp.text().await.unwrap();
    assert!(html.contains("Tag:"));
    assert!(html.contains("1 posts"));
}

#[tokio::test]
async fn test_tag_page_nonexistent() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .get(format!("{}/tags/ghost-tag", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let html = resp.text().await.unwrap();
    assert!(html.contains("0 posts"));
}

#[tokio::test]
async fn test_archive_page() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create posts
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Archive Post",
            "slug": "archive-post",
            "content": "# Archive"
        }))
        .send()
        .await
        .unwrap();

    let resp = client
        .get(format!("{}/archive", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let html = resp.text().await.unwrap();
    assert!(html.contains("Archive"));
}

#[tokio::test]
async fn test_get_file_serving() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Upload a file first
    let data = base64::engine::general_purpose::STANDARD.encode(b"file content for serving");
    let resp = client
        .post(format!("{}/api/files", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "filename": "serve.txt",
            "data": data,
            "mimetype": "text/plain"
        }))
        .send()
        .await
        .unwrap();
    let file_id: serde_json::Value = resp.json().await.unwrap();
    let fid = file_id["id"].as_str().unwrap();

    // Serve the file (public route, no auth needed)
    let resp = client
        .get(format!("{}/api/files/{}", base, fid))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let body = resp.text().await.unwrap();
    assert_eq!(body, "file content for serving");
}

#[tokio::test]
async fn test_get_file_not_found() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .get(format!("{}/api/files/nonexistent-id", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
}
