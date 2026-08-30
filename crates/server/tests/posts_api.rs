mod common;

use base64::Engine;
use common::{setup, start_server};

#[tokio::test]
async fn test_create_post() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "My First Post",
            "content": "# Hello\n\nThis is my first post.",
            "tags": ["rust", "blog"]
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), 201);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["slug"], "my-first-post");
    assert_eq!(body["status"], "published");
}

#[tokio::test]
async fn test_create_post_draft() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Draft Post",
            "content": "# Draft",
            "draft": true
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), 201);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["status"], "draft");
}

#[tokio::test]
async fn test_create_post_with_slug() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Custom Slug",
            "slug": "my-custom-slug",
            "content": "# Custom"
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), 201);
    assert_eq!(
        resp.json::<serde_json::Value>().await.unwrap()["slug"],
        "my-custom-slug"
    );
}

#[tokio::test]
async fn test_create_post_missing_title() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "content": "# No Title"
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), 400);
}

#[tokio::test]
async fn test_create_post_duplicate_slug() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create first post
    let resp = client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "First",
            "slug": "same-slug",
            "content": "# First"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);

    // Create second post with same slug → 409
    let resp = client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Second",
            "slug": "same-slug",
            "content": "# Second"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 409);
}

#[tokio::test]
async fn test_list_posts() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create a post first
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({"title": "Post A", "content": "# A"}))
        .send()
        .await
        .unwrap();

    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({"title": "Post B", "content": "# B"}))
        .send()
        .await
        .unwrap();

    let resp = client
        .get(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);

    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["total"], 2);
    assert_eq!(body["items"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn test_get_post() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "My Post",
            "slug": "my-post",
            "content": "# Hello\n\n**bold** text"
        }))
        .send()
        .await
        .unwrap();

    // Get
    let resp = client
        .get(format!("{}/api/posts/my-post", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);

    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["slug"], "my-post");
    assert_eq!(body["title"], "My Post");
    assert!(body["content"].as_str().unwrap().contains("<h1>"));
    assert!(body["content"].as_str().unwrap().contains("<strong>"));
}

#[tokio::test]
async fn test_get_post_views_readonly() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create and publish a post
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Readonly Views",
            "slug": "readonly-views",
            "content": "# Readonly"
        }))
        .send()
        .await
        .unwrap();

    // Repeated API reads are read-only: views stay 0 and stay consistent.
    // The response must expose the `views` field.
    for _ in 0..2 {
        let resp = client
            .get(format!("{}/api/posts/readonly-views", base))
            .header("Authorization", format!("Bearer {}", ctx.api_key))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 200);
        let body: serde_json::Value = resp.json().await.unwrap();
        assert_eq!(body["views"], 0);
    }
}

#[tokio::test]
async fn test_get_post_not_found() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .get(format!("{}/api/posts/nonexistent", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
}

#[tokio::test]
async fn test_update_post() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Original",
            "slug": "update-test",
            "content": "# Original content"
        }))
        .send()
        .await
        .unwrap();

    // Update
    let resp = client
        .put(format!("{}/api/posts/update-test", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Updated Title",
            "content": "# Updated content"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);

    // Verify
    let post = client
        .get(format!("{}/api/posts/update-test", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    let body: serde_json::Value = post.json().await.unwrap();
    assert_eq!(body["title"], "Updated Title");
    assert!(body["raw_content"]
        .as_str()
        .unwrap()
        .contains("Updated content"));
}

#[tokio::test]
async fn test_delete_post() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "To Delete",
            "slug": "to-delete",
            "content": "# Delete me"
        }))
        .send()
        .await
        .unwrap();

    // Delete
    let resp = client
        .delete(format!("{}/api/posts/to-delete", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);

    // Verify deleted
    let resp = client
        .get(format!("{}/api/posts/to-delete", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
}

#[tokio::test]
async fn test_publish_unpublish() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Create as draft
    client
        .post(format!("{}/api/posts", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "title": "Toggle",
            "slug": "toggle",
            "content": "# Toggle",
            "draft": true
        }))
        .send()
        .await
        .unwrap();

    // Publish
    let resp = client
        .patch(format!("{}/api/posts/toggle/publish", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({"publish": true}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);

    // Check status
    let post = client
        .get(format!("{}/api/posts/toggle", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(
        post.json::<serde_json::Value>().await.unwrap()["status"],
        "published"
    );

    // Unpublish
    client
        .patch(format!("{}/api/posts/toggle/publish", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({"publish": false}))
        .send()
        .await
        .unwrap();
}

#[tokio::test]
async fn test_publish_not_found() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .patch(format!("{}/api/posts/ghost/publish", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({"publish": true}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
}

#[tokio::test]
async fn test_upload_file() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let data = base64::engine::general_purpose::STANDARD.encode(b"hello world");

    let resp = client
        .post(format!("{}/api/files", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "filename": "test.txt",
            "data": data,
            "mimetype": "text/plain"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);

    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["filename"], "test.txt");
    assert!(body["id"].as_str().unwrap().len() > 0);
}

#[tokio::test]
async fn test_upload_file_invalid_base64() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .post(format!("{}/api/files", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "filename": "bad.txt",
            "data": "!!!not-base64!!!"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 400);
}

#[tokio::test]
async fn test_delete_file() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Upload
    let data = base64::engine::general_purpose::STANDARD.encode(b"file content");
    let resp = client
        .post(format!("{}/api/files", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({
            "filename": "del.txt",
            "data": data,
            "mimetype": "text/plain"
        }))
        .send()
        .await
        .unwrap();
    let file_id = resp.json::<serde_json::Value>().await.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Delete
    let resp = client
        .delete(format!("{}/api/files/{}", base, file_id))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);

    // Delete again → 404
    let resp = client
        .delete(format!("{}/api/files/{}", base, file_id))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
}
