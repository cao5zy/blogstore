mod common;

use base64::Engine;
use common::{setup, setup_with_base_url_and_public_url, start_server};
use std::io::Write;

fn test_client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

async fn create_post(
    api_base: &str,
    api_key: &str,
    slug: &str,
    title: &str,
    tags: &[&str],
    draft: bool,
) {
    let client = test_client();
    client
        .post(format!("{}/api/posts", api_base))
        .header("Authorization", format!("Bearer {}", api_key))
        .json(&serde_json::json!({
            "title": title,
            "slug": slug,
            "content": format!("# {}", title),
            "tags": tags,
            "draft": draft,
        }))
        .send()
        .await
        .unwrap();
}

#[tokio::test]
async fn test_empty_feed_and_sitemap() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = test_client();

    let atom = client
        .get(format!("{}/atom.xml", base))
        .send()
        .await
        .unwrap();
    assert_eq!(atom.status(), 200);
    let ct = atom
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(ct.starts_with("application/atom+xml"), "got {}", ct);
    let body = atom.text().await.unwrap();
    assert!(body.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\">"));
    assert!(body.contains("<title>Test Blog</title>"));
    assert!(body.contains("<author>"));
    assert!(body.contains("<id>/atom.xml</id>"));
    assert!(body.contains("<link rel=\"self\""));
    assert!(!body.contains("<entry>"));

    let sitemap = client
        .get(format!("{}/sitemap.xml", base))
        .send()
        .await
        .unwrap();
    assert_eq!(sitemap.status(), 200);
    let ct = sitemap
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(ct.starts_with("application/xml"), "got {}", ct);
    let body = sitemap.text().await.unwrap();
    assert!(body.contains("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">"));
    assert!(body.contains("<loc>/</loc>"));
    assert!(body.contains("<loc>/archive</loc>"));
    assert!(!body.contains("<lastmod>"));
}

#[tokio::test]
async fn test_draft_excluded_published_included_then_unpublished() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;

    // Draft must not appear
    create_post(
        &base,
        &ctx.api_key,
        "draft-one",
        "Draft One",
        &["rust"],
        true,
    )
    .await;
    let client = test_client();
    let body = client
        .get(format!("{}/atom.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!body.contains("Draft One"));
    assert!(!body.contains("/posts/draft-one"));

    let sitemap = client
        .get(format!("{}/sitemap.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!sitemap.contains("/posts/draft-one"));

    // Publish it
    client
        .patch(format!("{}/api/posts/draft-one/publish", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({"publish": true}))
        .send()
        .await
        .unwrap();

    let body = client
        .get(format!("{}/atom.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("Draft One"));
    assert!(body.contains("/posts/draft-one"));

    let sitemap = client
        .get(format!("{}/sitemap.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(sitemap.contains("/posts/draft-one"));

    // Unpublish (set back to draft)
    client
        .patch(format!("{}/api/posts/draft-one/publish", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .json(&serde_json::json!({"publish": false}))
        .send()
        .await
        .unwrap();

    let body = client
        .get(format!("{}/atom.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!body.contains("/posts/draft-one"));
}

#[tokio::test]
async fn test_feed_limit_20() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;

    for i in 0..25 {
        create_post(
            &base,
            &ctx.api_key,
            &format!("post-{i:02}"),
            &format!("Post {}", i),
            &[],
            false,
        )
        .await;
    }

    let client = test_client();
    let body = client
        .get(format!("{}/atom.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    let count = body.matches("<entry>").count();
    assert_eq!(count, 20);
}


#[tokio::test]
async fn test_feed_alias_matches_atom() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    create_post(
        &base,
        &ctx.api_key,
        "alias-post",
        "Alias Post",
        &["rust"],
        false,
    )
    .await;

    let client = test_client();
    let atom = client
        .get(format!("{}/atom.xml", base))
        .send()
        .await
        .unwrap();
    let atom_ct = atom
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let atom_body = atom.text().await.unwrap();

    let feed = client
        .get(format!("{}/feed.xml", base))
        .send()
        .await
        .unwrap();
    let feed_ct = feed
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let feed_body = feed.text().await.unwrap();

    assert_eq!(atom_ct, feed_ct);
    assert_eq!(atom_body, feed_body);
}

#[tokio::test]
async fn test_xml_escape_in_feed() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    create_post(
        &base,
        &ctx.api_key,
        "escape-post",
        "A & B < C",
        &["Rust & Web"],
        false,
    )
    .await;

    let client = test_client();
    let body = client
        .get(format!("{}/atom.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    assert!(body.contains("<title>A &amp; B &lt; C</title>"));
    assert!(body.contains("<category term=\"Rust &amp; Web\" />"));
}

#[tokio::test]
async fn test_base_url_prefix() {
    let (app, ctx) = setup_with_base_url_and_public_url("/blog".to_string(), None).await;
    let base = start_server(app).await;
    let api_base = format!("{}/blog", base);

    create_post(
        &api_base,
        &ctx.api_key,
        "prefixed-post",
        "Prefixed Post",
        &["rust"],
        false,
    )
    .await;

    let client = test_client();
    let body = client
        .get(format!("{}/blog/atom.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("<id>/blog/atom.xml</id>"));
    assert!(body.contains("<link href=\"/blog/posts/prefixed-post\" />"));

    let sitemap = client
        .get(format!("{}/blog/sitemap.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(sitemap.contains("<loc>/blog/</loc>"));
    assert!(sitemap.contains("<loc>/blog/archive</loc>"));
    assert!(sitemap.contains("<loc>/blog/posts/prefixed-post</loc>"));
    assert!(sitemap.contains("<loc>/blog/tags/rust</loc>"));

    // Discovery link on the home page must include the prefix.
    let resp = client.get(format!("{}/blog", base)).send().await.unwrap();
    assert_eq!(resp.status(), 200);
    let html = resp.text().await.unwrap();
    assert!(html.contains(r#"href="/blog/atom.xml""#));
}

#[tokio::test]
async fn test_atom_feed_does_not_increment_views() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    create_post(&base, &ctx.api_key, "view-safe", "View Safe", &[], false).await;

    let client = test_client();
    let views_before: serde_json::Value = client
        .get(format!("{}/api/posts/view-safe", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    // Fetch feed with a normal browser UA
    client
        .get(format!("{}/atom.xml", base))
        .header("User-Agent", "Mozilla/5.0 (compatible; NormalBrowser/1.0)")
        .send()
        .await
        .unwrap();

    let views_after: serde_json::Value = client
        .get(format!("{}/api/posts/view-safe", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    assert_eq!(views_before["views"], views_after["views"]);
}

#[tokio::test]
async fn test_sitemap_excludes_static_prefix_and_pagination() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    create_post(
        &base,
        &ctx.api_key,
        "sitemap-post",
        "Sitemap Post",
        &["rust"],
        false,
    )
    .await;

    // Upload a static site so the prefix exists in the config and DB
    let client = test_client();
    let zip = {
        let mut buf = Vec::new();
        let mut zip_writer = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let options: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip_writer.start_file("index.html", options).unwrap();
        zip_writer.write_all(b"<html></html>").unwrap();
        zip_writer.finish().unwrap();
        base64::engine::general_purpose::STANDARD.encode(&buf)
    };
    client
        .post(format!("{}/api/static-sites", base))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .multipart(
            reqwest::multipart::Form::new()
                .text("file", zip)
                .text("retention_days", "1"),
        )
        .send()
        .await
        .unwrap();

    let sitemap = client
        .get(format!("{}/sitemap.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    assert!(!sitemap.contains("__static__files"));
    assert!(!sitemap.contains("?page="));
}

#[tokio::test]
async fn test_public_url_absolute_urls() {
    let (app, ctx) = setup_with_base_url_and_public_url(
        "/blog".to_string(),
        Some("https://example.com".to_string()),
    )
    .await;
    let base = start_server(app).await;
    let api_base = format!("{}/blog", base);
    create_post(
        &api_base,
        &ctx.api_key,
        "abs-post",
        "Abs Post",
        &["rust"],
        false,
    )
    .await;

    let client = test_client();
    let atom = client
        .get(format!("{}/blog/atom.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(atom.contains("<id>https://example.com/blog/atom.xml</id>"));
    assert!(atom.contains("<link href=\"https://example.com/blog/posts/abs-post\" />"));

    let sitemap = client
        .get(format!("{}/blog/sitemap.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(sitemap.contains("<loc>https://example.com/blog/</loc>"));
    assert!(sitemap.contains("<loc>https://example.com/blog/posts/abs-post</loc>"));
}

#[tokio::test]
async fn test_no_public_url_path_absolute() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    create_post(&base, &ctx.api_key, "rel-post", "Rel Post", &[], false).await;

    let client = test_client();
    let atom = client
        .get(format!("{}/atom.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(atom.contains("<id>/atom.xml</id>"));
    assert!(atom.contains("<link href=\"/posts/rel-post\" />"));

    let sitemap = client
        .get(format!("{}/sitemap.xml", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(sitemap.contains("<loc>/</loc>"));
    assert!(sitemap.contains("<loc>/posts/rel-post</loc>"));
}

#[tokio::test]
async fn test_atom_discovery_link_on_homepage() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = test_client();
    let html = client
        .get(format!("{}/", base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains(r#"<link rel="alternate" type="application/atom+xml""#));
    assert!(html.contains(r#"href="/atom.xml""#));
}
