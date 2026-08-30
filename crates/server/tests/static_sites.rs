mod common;

use std::io::Write;

use chrono::DateTime;
use common::{setup, setup_with_static_sites, start_server};
use reqwest::multipart;

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            zip.start_file(*name, options).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }
    cursor.into_inner()
}

async fn upload_zip(
    client: &reqwest::Client,
    base: &str,
    api_key: &str,
    zip: Vec<u8>,
    entry: Option<&str>,
    retention_days: Option<&str>,
) -> reqwest::Response {
    let mut part = multipart::Part::bytes(zip)
        .file_name("site.zip")
        .mime_str("application/zip")
        .unwrap();
    // reqwest does not set Content-Type for the part unless we use the builder above.
    let _ = &mut part;
    let mut form = multipart::Form::new().part("file", part);
    if let Some(e) = entry {
        form = form.text("entry", e.to_string());
    }
    if let Some(r) = retention_days {
        form = form.text("retention_days", r.to_string());
    }

    client
        .post(format!("{}/api/static-sites", base))
        .header("Authorization", format!("Bearer {}", api_key))
        .multipart(form)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn test_upload_and_serve_static_site() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let zip = make_zip(&[
        ("index.html", b"<h1>Hello</h1>"),
        ("assets/style.css", b"body { color: red; }"),
    ]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 200);

    let body: serde_json::Value = resp.json().await.unwrap();
    let url = body["url"].as_str().unwrap();
    let id = body["id"].as_str().unwrap();
    assert!(url.starts_with("/__static__files/"));
    assert!(url.ends_with("/index.html"));
    assert_eq!(body["entry"], "index.html");

    // Serve entry
    let resp = client.get(format!("{}{}", base, url)).send().await.unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "<h1>Hello</h1>");

    // Headers on a fresh request
    let resp = client.get(format!("{}{}", base, url)).send().await.unwrap();
    assert!(resp.headers().get("content-security-policy").is_some());
    assert!(resp.headers().get("cache-control").is_some());

    // Serve asset with correct content type
    let asset_url = format!("{}/__static__files/{}/assets/style.css", base, id);
    let resp = client.get(&asset_url).send().await.unwrap();
    assert_eq!(resp.status(), 200);
    let ct = resp
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(ct.contains("css"));
}

#[tokio::test]
async fn test_nested_zip_entry_stripping() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let zip = make_zip(&[
        ("mysite/dist/index.html", b"<h1>Nested</h1>"),
        ("mysite/dist/app.js", b"console.log(1);"),
    ]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 200);

    let body: serde_json::Value = resp.json().await.unwrap();
    let id = body["id"].as_str().unwrap();
    assert!(body["url"].as_str().unwrap().ends_with("/index.html"));

    let resp = client
        .get(format!("{}/__static__files/{}/index.html", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "<h1>Nested</h1>");

    let resp = client
        .get(format!("{}/__static__files/{}/app.js", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let text = resp.text().await.unwrap();
    assert_eq!(text, "console.log(1);");
}

#[tokio::test]
async fn test_multiple_html_requires_entry() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let zip = make_zip(&[
        ("index.html", b"<h1>Index</h1>"),
        ("about.html", b"<h1>About</h1>"),
    ]);

    // Without entry parameter -> 400 with candidate list
    let resp = upload_zip(&client, &base, &ctx.api_key, zip.clone(), None, None).await;
    assert_eq!(resp.status(), 400);
    let text = resp.text().await.unwrap();
    assert!(text.contains("multiple HTML files found, specify entry"));
    assert!(text.contains("index.html"));
    assert!(text.contains("about.html"));

    // With entry parameter -> success
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, Some("about.html"), None).await;
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.unwrap();
    let id = body["id"].as_str().unwrap();
    assert!(body["url"].as_str().unwrap().ends_with("/about.html"));

    let resp = client
        .get(format!("{}/__static__files/{}/about.html", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
}

#[tokio::test]
async fn test_no_html_and_invalid_entry() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // No HTML at entry level
    let zip = make_zip(&[("style.css", b"body{}"), ("app.js", b"x")]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 400);
    let text = resp.text().await.unwrap();
    assert!(text.contains("no HTML file found at entry level"));

    // entry with slash
    let zip = make_zip(&[("index.html", b"<h1></h1>")]);
    let resp = upload_zip(
        &client,
        &base,
        &ctx.api_key,
        zip.clone(),
        Some("sub/index.html"),
        None,
    )
    .await;
    assert_eq!(resp.status(), 400);

    // entry with ..
    let resp = upload_zip(
        &client,
        &base,
        &ctx.api_key,
        zip.clone(),
        Some("../x.html"),
        None,
    )
    .await;
    assert_eq!(resp.status(), 400);

    // missing entry file
    let resp = upload_zip(
        &client,
        &base,
        &ctx.api_key,
        zip.clone(),
        Some("missing.html"),
        None,
    )
    .await;
    assert_eq!(resp.status(), 400);

    // non-html entry
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, Some("style.css"), None).await;
    assert_eq!(resp.status(), 400);
}

#[tokio::test]
async fn test_retention_days_validation() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();
    let zip = make_zip(&[("index.html", b"<h1></h1>")]);

    let resp = upload_zip(&client, &base, &ctx.api_key, zip.clone(), None, Some("0")).await;
    assert_eq!(resp.status(), 400);

    // Below the 1-minute lower bound (~8.6 seconds) is invalid
    let resp = upload_zip(
        &client,
        &base,
        &ctx.api_key,
        zip.clone(),
        None,
        Some("0.0001"),
    )
    .await;
    assert_eq!(resp.status(), 400);

    let resp = upload_zip(&client, &base, &ctx.api_key, zip.clone(), None, Some("500")).await;
    assert_eq!(resp.status(), 400);

    let resp = upload_zip(&client, &base, &ctx.api_key, zip.clone(), None, Some("abc")).await;
    assert_eq!(resp.status(), 400);

    // NaN and infinity must be rejected explicitly
    let resp = upload_zip(&client, &base, &ctx.api_key, zip.clone(), None, Some("NaN")).await;
    assert_eq!(resp.status(), 400);
    let text = resp.text().await.unwrap();
    assert!(text.contains("finite"), "unexpected error: {}", text);

    let resp = upload_zip(&client, &base, &ctx.api_key, zip.clone(), None, Some("inf")).await;
    assert_eq!(resp.status(), 400);
    let text = resp.text().await.unwrap();
    assert!(text.contains("finite"), "unexpected error: {}", text);

    let resp = upload_zip(&client, &base, &ctx.api_key, zip.clone(), None, Some("14")).await;
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.unwrap();
    let expires_at = DateTime::parse_from_rfc3339(body["expires_at"].as_str().unwrap())
        .unwrap()
        .with_timezone(&chrono::Utc);
    let now = chrono::Utc::now();
    let diff_secs = (expires_at - now).num_seconds();
    assert!(diff_secs >= 14 * 86400 - 60 && diff_secs <= 14 * 86400 + 60);

    // Fractional days are supported: 0.5 days = 12 hours
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, Some("0.5")).await;
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.unwrap();
    let expires_at = DateTime::parse_from_rfc3339(body["expires_at"].as_str().unwrap())
        .unwrap()
        .with_timezone(&chrono::Utc);
    let now = chrono::Utc::now();
    let diff_secs = (expires_at - now).num_seconds();
    assert!(diff_secs >= 43200 - 60 && diff_secs <= 43200 + 60);
}

#[tokio::test]
async fn test_zip_security_and_empty() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Path traversal
    let zip = make_zip(&[("../evil.html", b"<h1>evil</h1>")]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 400);

    // Duplicate normalized paths (different raw names, same sanitized path)
    let zip = make_zip(&[("index.html", b"a"), ("./index.html", b"b")]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 400);
    let text = resp.text().await.unwrap();
    assert!(text.contains("Duplicate"));

    // Empty zip
    let zip = make_zip(&[]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 400);
}

#[tokio::test]
async fn test_expired_site_returns_gone_and_cleans_storage() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let zip = make_zip(&[
        ("index.html", b"<h1>Expired</h1>"),
        ("style.css", b"body{}"),
    ]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.unwrap();
    let id = body["id"].as_str().unwrap();

    let files = blogstore_core::db::get_static_site_files(&ctx.pool, id)
        .await
        .unwrap();
    assert!(!files.is_empty());
    for f in &files {
        assert!(ctx.storage.contains(&f.object_key));
    }

    // Force expiration
    sqlx::query("UPDATE static_sites SET expires_at = ?1 WHERE id = ?2")
        .bind("2000-01-01T00:00:00Z")
        .bind(id)
        .execute(&ctx.pool)
        .await
        .unwrap();

    let resp = client
        .get(format!("{}/__static__files/{}/index.html", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 410);
    let text = resp.text().await.unwrap();
    assert!(text.contains("expired"));

    // Subsequent request -> 404
    let resp = client
        .get(format!("{}/__static__files/{}/index.html", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);

    // Storage objects removed
    for f in &files {
        assert!(!ctx.storage.contains(&f.object_key));
    }
}

#[tokio::test]
async fn test_unknown_or_malformed_site_id() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let resp = client
        .get(format!(
            "{}/__static__files/{}/index.html",
            base,
            uuid::Uuid::new_v4()
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["error"], "not_found");

    let resp = client
        .get(format!("{}/__static__files/not-a-uuid/index.html", base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["error"], "not_found");
}

#[tokio::test]
async fn test_delete_static_site() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let zip = make_zip(&[("index.html", b"<h1></h1>"), ("style.css", b"body{}")]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 200);
    let id = resp.json::<serde_json::Value>().await.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let files = blogstore_core::db::get_static_site_files(&ctx.pool, &id)
        .await
        .unwrap();

    // Without auth -> 401
    let resp = client
        .delete(format!("{}/api/static-sites/{}", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 401);

    // Unknown id -> 404
    let resp = client
        .delete(format!(
            "{}/api/static-sites/{}",
            base,
            uuid::Uuid::new_v4()
        ))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);

    // With auth -> 204
    let resp = client
        .delete(format!("{}/api/static-sites/{}", base, id))
        .header("Authorization", format!("Bearer {}", ctx.api_key))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 204);

    // Subsequent GET -> 404
    let resp = client
        .get(format!("{}/__static__files/{}/index.html", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);

    // Objects gone
    for f in &files {
        assert!(!ctx.storage.contains(&f.object_key));
    }
}

#[tokio::test]
async fn test_upload_static_site_requires_auth() {
    let (app, _ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();
    let zip = make_zip(&[("index.html", b"<h1></h1>")]);

    let resp = client
        .post(format!("{}/api/static-sites", base))
        .multipart(
            multipart::Form::new().part("file", multipart::Part::bytes(zip).file_name("site.zip")),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 401);
}

#[tokio::test]
async fn test_entry_root_and_trailing_slash() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let zip = make_zip(&[("index.html", b"<h1>Root</h1>")]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 200);
    let id = resp.json::<serde_json::Value>().await.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let resp = client
        .get(format!("{}/__static__files/{}", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "<h1>Root</h1>");

    let resp = client
        .get(format!("{}/__static__files/{}/", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "<h1>Root</h1>");
}

#[tokio::test]
async fn test_upload_file_count_limit() {
    let mut cfg = blogstore_server::config::StaticSitesConfig::default();
    cfg.max_files = 2;

    let (app, ctx) = setup_with_static_sites(cfg).await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    let zip = make_zip(&[
        ("index.html", b"<h1></h1>"),
        ("a.css", b"a"),
        ("b.css", b"b"),
    ]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 400);
}

#[tokio::test]
async fn test_serve_file_with_percent_encoded_path() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Space in filename: browser sends the encoded form.
    let index_html = r#"<html><body><img src="my image.png"></body></html>"#;
    let zip = make_zip(&[
        ("index.html", index_html.as_bytes()),
        ("my image.png", b"PNG-bytes"),
        ("100%2Edone.html", b"percent-body"),
    ]);
    // Two HTML files at entry level => must specify entry so the upload succeeds.
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, Some("index.html"), None).await;
    assert_eq!(resp.status(), 200);

    let body: serde_json::Value = resp.json().await.unwrap();
    let id = body["id"].as_str().unwrap();

    let resp = client
        .get(format!("{}/__static__files/{}/my%20image.png", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "PNG-bytes");

    // Literal "%2E" in filename must be requested as "%252E"; double-decoding would turn it
    // into "100.done.html" and 404.
    let resp = client
        .get(format!("{}/__static__files/{}/100%252Edone.html", base, id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "percent-body");
}

#[tokio::test]
async fn test_multi_sibling_directories_no_html_at_entry_level() {
    let (app, ctx) = setup().await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // Two sibling directories below a shared root; no HTML lives directly at the stripped level.
    let zip = make_zip(&[
        ("common/docs/index.html", b"<h1>Docs</h1>"),
        ("common/static/app.js", b"console.log(1);"),
    ]);
    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 400);
    let text = resp.text().await.unwrap();
    assert!(
        text.contains("no HTML file found at entry level"),
        "unexpected error: {}",
        text
    );
}

#[tokio::test]
async fn test_upload_total_size_limit() {
    let mut cfg = blogstore_server::config::StaticSitesConfig::default();
    cfg.max_total_size_mb = 1;

    let (app, ctx) = setup_with_static_sites(cfg).await;
    let base = start_server(app).await;
    let client = reqwest::Client::new();

    // 1.5 MB of pseudo-random-ish bytes (Stored compression => no real compression).
    let big_data: Vec<u8> = (0..(1_500_000u64))
        .map(|i| ((i * 7 + 13) % 256) as u8)
        .collect();
    let zip = make_zip(&[("index.html", &big_data)]);

    let resp = upload_zip(&client, &base, &ctx.api_key, zip, None, None).await;
    assert_eq!(resp.status(), 400);
    let text = resp.text().await.unwrap();
    assert!(text.contains("Total uncompressed size exceeds limit of 1 MB"));
}
