use std::sync::Arc;

use axum::{
    extract::State,
    http::{header, StatusCode},
    response::IntoResponse,
};
use chrono::Utc;

use blogstore_core::db;

use crate::handlers::pages::cache_key;
use crate::handlers::pages::cached_html;
use crate::state::AppState;

/// Escape characters that are not allowed in XML text/attribute values.
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Context needed to render syndication XML. Extracted from `AppState` so the
/// pure render functions can be unit-tested without a full application state.
struct FeedContext<'a> {
    base_url: &'a str,
    public_url: Option<&'a str>,
    site_name: &'a str,
}

impl<'a> From<&'a AppState> for FeedContext<'a> {
    fn from(state: &'a AppState) -> Self {
        Self {
            base_url: &state.base_url,
            public_url: state.public_url.as_deref(),
            site_name: &state.site_name,
        }
    }
}

/// Build a URL for syndication output.
///
/// - When `public_url` is set: `public_url + base_url + path`
/// - Otherwise: `base_url + path` (path-absolute)
fn build_url(public_url: Option<&str>, base_url: &str, path: &str) -> String {
    match public_url {
        Some(origin) => format!("{}{}{}", origin, base_url, path),
        None => format!("{}{}", base_url, path),
    }
}

fn render_atom(
    ctx: &FeedContext<'_>,
    entries: &[blogstore_core::db::FeedEntry],
    now_rfc3339: &str,
) -> String {
    let self_url = build_url(ctx.public_url, ctx.base_url, "/atom.xml");
    let site_name = xml_escape(ctx.site_name);

    let feed_updated = entries
        .iter()
        .map(|e| e.updated_at.as_str())
        .max()
        .unwrap_or(now_rfc3339);

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    xml.push_str("<feed xmlns=\"http://www.w3.org/2005/Atom\">\n");
    xml.push_str(&format!("  <title>{site_name}</title>\n"));
    xml.push_str(&format!("  <id>{}</id>\n", xml_escape(&self_url)));
    xml.push_str(&format!(
        "  <link rel=\"self\" type=\"application/atom+xml\" href=\"{}\" />\n",
        xml_escape(&self_url)
    ));
    xml.push_str(&format!("  <updated>{feed_updated}</updated>\n"));
    xml.push_str("  <author>\n");
    xml.push_str(&format!("    <name>{site_name}</name>\n"));
    xml.push_str("  </author>\n");

    for entry in entries {
        let post_url = build_url(
            ctx.public_url,
            ctx.base_url,
            &format!("/posts/{}", entry.slug),
        );
        let title = xml_escape(&entry.title);
        let summary = xml_escape(&entry.excerpt);

        xml.push_str("  <entry>\n");
        xml.push_str(&format!("    <title>{title}</title>\n"));
        xml.push_str(&format!(
            "    <link href=\"{}\" />\n",
            xml_escape(&post_url)
        ));
        xml.push_str(&format!("    <id>{}</id>\n", xml_escape(&post_url)));
        xml.push_str(&format!(
            "    <published>{}</published>\n",
            entry.created_at
        ));
        xml.push_str(&format!("    <updated>{}</updated>\n", entry.updated_at));
        xml.push_str(&format!("    <summary>{summary}</summary>\n"));
        for tag in &entry.tags {
            xml.push_str(&format!("    <category term=\"{}\" />\n", xml_escape(tag)));
        }
        xml.push_str("  </entry>\n");
    }

    xml.push_str("</feed>\n");
    xml
}

fn render_sitemap(
    ctx: &FeedContext<'_>,
    posts: &[(String, String)],
    tags: &[(String, String)],
    global_lastmod: Option<&str>,
) -> String {
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    xml.push_str("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");

    let mut write_url = |loc: &str, lastmod: Option<&str>| {
        xml.push_str("  <url>\n");
        xml.push_str(&format!("    <loc>{}</loc>\n", xml_escape(loc)));
        if let Some(lm) = lastmod {
            xml.push_str(&format!("    <lastmod>{lm}</lastmod>\n"));
        }
        xml.push_str("  </url>\n");
    };

    let home_url = build_url(ctx.public_url, ctx.base_url, "/");
    write_url(&home_url, global_lastmod);

    let archive_url = build_url(ctx.public_url, ctx.base_url, "/archive");
    write_url(&archive_url, global_lastmod);

    for (slug, updated_at) in posts {
        let loc = build_url(ctx.public_url, ctx.base_url, &format!("/posts/{slug}"));
        write_url(&loc, Some(updated_at));
    }

    for (tag_slug, updated_at) in tags {
        let loc = build_url(ctx.public_url, ctx.base_url, &format!("/tags/{tag_slug}"));
        write_url(&loc, Some(updated_at));
    }

    xml.push_str("</urlset>\n");
    xml
}

/// Shared implementation for `/atom.xml` and `/feed.xml`.
async fn serve_atom(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, StatusCode> {
    let cache_key_str = cache_key(&state.base_url, "/atom.xml");

    let body = cached_html(&state.html_cache, &cache_key_str, async {
        let entries = db::recent_published_posts_for_feed(&state.db, 20)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let now = Utc::now().to_rfc3339();
        Ok(render_atom(
            &FeedContext::from(state.as_ref()),
            &entries,
            &now,
        ))
    })
    .await?;

    Ok((
        [(header::CONTENT_TYPE, "application/atom+xml; charset=utf-8")],
        body,
    ))
}

/// `GET {BASE_URL}/atom.xml` — Canonical Atom 1.0 feed.
pub async fn atom_handler(state: State<Arc<AppState>>) -> Result<impl IntoResponse, StatusCode> {
    serve_atom(state).await
}

/// `GET {BASE_URL}/feed.xml` — Alias for the Atom feed (same body, same cache key).
pub async fn feed_handler(state: State<Arc<AppState>>) -> Result<impl IntoResponse, StatusCode> {
    serve_atom(state).await
}

/// `GET {BASE_URL}/sitemap.xml` — XML sitemap.
pub async fn sitemap_handler(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, StatusCode> {
    let cache_key_str = cache_key(&state.base_url, "/sitemap.xml");

    let body = cached_html(&state.html_cache, &cache_key_str, async {
        let posts = db::published_posts_for_sitemap(&state.db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let tags = db::sitemap_tags(&state.db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let global_lastmod = db::max_updated_at_published(&state.db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(render_sitemap(
            &FeedContext::from(state.as_ref()),
            &posts,
            &tags,
            global_lastmod.as_deref(),
        ))
    })
    .await?;

    Ok((
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        body,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx<'a>(
        public_url: Option<&'a str>,
        base_url: &'a str,
        site_name: &'a str,
    ) -> FeedContext<'a> {
        FeedContext {
            base_url,
            public_url,
            site_name,
        }
    }

    #[test]
    fn test_xml_escape_basic() {
        assert_eq!(xml_escape("&"), "&amp;");
        assert_eq!(xml_escape("<"), "&lt;");
        assert_eq!(xml_escape(">"), "&gt;");
        assert_eq!(xml_escape("\""), "&quot;");
        assert_eq!(xml_escape("'"), "&apos;");
    }

    #[test]
    fn test_xml_escape_chinese_title() {
        let input = "Rust 与 Atom <feed>";
        assert_eq!(xml_escape(input), "Rust 与 Atom &lt;feed&gt;");
    }

    #[test]
    fn test_xml_escape_ampersand_combo() {
        // Ensure escaped '&' is not re-escaped.
        assert_eq!(xml_escape("A &amp; B"), "A &amp;amp; B");
    }

    #[test]
    fn test_build_url_public_and_base() {
        assert_eq!(
            build_url(Some("https://example.com"), "/blog", "/atom.xml"),
            "https://example.com/blog/atom.xml"
        );
    }

    #[test]
    fn test_build_url_path_absolute() {
        assert_eq!(build_url(None, "/blog", "/atom.xml"), "/blog/atom.xml");
        assert_eq!(build_url(None, "", "/atom.xml"), "/atom.xml");
    }

    #[test]
    fn test_render_atom_empty() {
        let ctx = ctx(None, "", "Test Blog");
        let xml = render_atom(&ctx, &[], "2026-09-01T00:00:00Z");
        assert!(xml.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\">"));
        assert!(xml.contains("<title>Test Blog</title>"));
        assert!(xml.contains("<author>"));
        assert!(xml.contains("<name>Test Blog</name>"));
        assert!(xml.contains("<id>/atom.xml</id>"));
        assert!(xml.contains("<link rel=\"self\""));
        assert!(xml.contains("<updated>2026-09-01T00:00:00Z</updated>"));
        assert!(!xml.contains("<entry>"));
    }

    #[test]
    fn test_render_atom_with_entries() {
        let ctx = ctx(Some("https://example.com"), "/blog", "Test Blog");
        let entries = vec![blogstore_core::db::FeedEntry {
            slug: "hello".to_string(),
            title: "Hello & Welcome".to_string(),
            excerpt: "Summary <content>".to_string(),
            tags: vec!["Rust".to_string(), "Web".to_string()],
            created_at: "2026-08-01T10:00:00Z".to_string(),
            updated_at: "2026-08-02T10:00:00Z".to_string(),
        }];
        let xml = render_atom(&ctx, &entries, "2026-09-01T00:00:00Z");
        assert!(xml.contains("<title>Hello &amp; Welcome</title>"));
        assert!(xml.contains("<summary>Summary &lt;content&gt;</summary>"));
        assert!(xml.contains("<link href=\"https://example.com/blog/posts/hello\" />"));
        assert!(xml.contains("<id>https://example.com/blog/posts/hello</id>"));
        assert!(xml.contains("<published>2026-08-01T10:00:00Z</published>"));
        assert!(xml.contains("<updated>2026-08-02T10:00:00Z</updated>"));
        assert!(xml.contains("<category term=\"Rust\" />"));
        assert!(xml.contains("<category term=\"Web\" />"));
        assert!(xml.contains("<updated>2026-08-02T10:00:00Z</updated>"));
    }

    #[test]
    fn test_render_sitemap_empty() {
        let ctx = ctx(None, "", "Test Blog");
        let xml = render_sitemap(&ctx, &[], &[], None);
        assert!(xml.contains("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">"));
        assert!(xml.contains("<loc>/</loc>"));
        assert!(xml.contains("<loc>/archive</loc>"));
        assert!(!xml.contains("<lastmod>"));
    }

    #[test]
    fn test_render_sitemap_with_content() {
        let ctx = ctx(Some("https://example.com"), "", "Test Blog");
        let posts = vec![("hello".to_string(), "2026-08-02T10:00:00Z".to_string())];
        let tags = vec![("rust".to_string(), "2026-08-03T10:00:00Z".to_string())];
        let xml = render_sitemap(&ctx, &posts, &tags, Some("2026-08-04T10:00:00Z"));
        assert!(xml.contains("<loc>https://example.com/</loc>"));
        assert!(xml.contains("<lastmod>2026-08-04T10:00:00Z</lastmod>"));
        assert!(xml.contains("<loc>https://example.com/posts/hello</loc>"));
        assert!(xml.contains("<loc>https://example.com/tags/rust</loc>"));
    }
}
