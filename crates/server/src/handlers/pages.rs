use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
};
use moka::future::Cache;

use blogstore_core::db;
use blogstore_core::models::*;
use blogstore_core::rendering::*;

use crate::state::AppState;

// ── Helpers ────────────────────────────────────────────────────

/// Generate a cache key from the request path (relative to base_url).
pub(crate) fn cache_key(base_url: &str, path: &str) -> String {
    if base_url.is_empty() {
        path.to_string()
    } else {
        format!("{}{}", base_url, path)
    }
}

/// Get or compute cached HTML.
pub(crate) async fn cached_html(
    cache: &Cache<String, String>,
    key: &str,
    compute: impl std::future::Future<Output = Result<String, StatusCode>>,
) -> Result<String, StatusCode> {
    if let Some(html) = cache.get(key).await {
        return Ok(html);
    }
    let html = compute.await?;
    cache.insert(key.to_string(), html.clone()).await;
    Ok(html)
}

/// Build the base page context.
fn base_ctx(state: &AppState) -> PageContext {
    PageContext {
        base_url: state.base_url.clone(),
        site_name: state.site_name.clone(),
        site_description: state.site_description.clone(),
    }
}

fn total_pages(total: i64, per_page: i64) -> i64 {
    if total == 0 {
        1
    } else {
        (total + per_page - 1) / per_page
    }
}

/// Detect known bots / crawlers via a lowercase substring blacklist on the
/// User-Agent. Bot requests must not increment the view counter.
fn is_bot_ua(user_agent: &str) -> bool {
    const BOT_PATTERNS: &[&str] = &[
        "bot",
        "crawler",
        "spider",
        "slurp",
        "facebookexternalhit",
        "twitterbot",
        "linkedinbot",
        "telegrambot",
        "whatsapp",
        "bingpreview",
        "googlebot",
        "mediapartners-google",
        "baiduspider",
        "yandexbot",
        "duckduckbot",
        "semrushbot",
    ];
    let ua = user_agent.to_lowercase();
    BOT_PATTERNS.iter().any(|pattern| ua.contains(pattern))
}

// ── Page Handlers ──────────────────────────────────────────────

/// `GET {BASE_URL}/` — Homepage with paginated post list.
pub async fn index_handler(
    State(state): State<Arc<AppState>>,
    Query(params): Query<PaginationParams>,
) -> Result<impl IntoResponse, StatusCode> {
    let page = params.page.unwrap_or(1).max(1);
    let per_page = 10i64;

    let cache_key_str = cache_key(&state.base_url, &format!("/?page={page}"));

    let html = cached_html(&state.html_cache, &cache_key_str, async {
        let result = db::list_posts(&state.db, "published", page, per_page)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let ctx = IndexContext {
            base: base_ctx(&state),
            posts: result.items,
            page,
            total_pages: total_pages(result.total, per_page),
            has_next: page < total_pages(result.total, per_page),
            has_prev: page > 1,
        };

        state
            .templates
            .render("index.html", &ctx)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await?;

    Ok(([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html))
}

/// `GET {BASE_URL}/posts/{slug}` — Single post page.
pub async fn post_handler(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, StatusCode> {
    let cache_key_str = cache_key(&state.base_url, &format!("/posts/{slug}"));

    // External view counting, decoupled from the moka HTML cache so cache hits
    // still increment the counter. Drafts / missing posts short-circuit with
    // 404 before any cache interaction (no counting, no cache pollution).
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok());
    let views = match user_agent {
        Some(ua) if is_bot_ua(ua) => match db::get_post_views(&state.db, &slug).await {
            Ok(Some(views)) => views,
            Ok(None) => return Err(StatusCode::NOT_FOUND),
            Err(e) => {
                tracing::warn!(error = %e, slug = %slug, "failed to read post views for bot request");
                0
            }
        },
        _ => match db::increment_post_views(&state.db, &slug).await {
            Ok(Some(views)) => views,
            Ok(None) => return Err(StatusCode::NOT_FOUND),
            Err(e) => {
                tracing::warn!(error = %e, slug = %slug, "failed to increment post views");
                match db::get_post_views(&state.db, &slug).await {
                    Ok(Some(views)) => views,
                    _ => 0,
                }
            }
        },
    };

    let html = cached_html(&state.html_cache, &cache_key_str, async {
        let post = db::get_post_by_slug(&state.db, &slug)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;

        if post.status != "published" {
            return Err(StatusCode::NOT_FOUND);
        }

        let tags = db::get_post_tags_by_slug(&state.db, &slug)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        // Replace image paths with full URLs
        let base_url = state.base_url.clone();
        let content_html = render_markdown(&post.content);
        let content_html = content_html.replace("/api/files/", &format!("{}/api/files/", base_url));

        let detail = PostDetail {
            slug: post.slug,
            title: post.title,
            content: content_html,
            raw_content: post.content.clone(),
            excerpt: post.excerpt,
            status: post.status,
            tags,
            // The real count is swapped in post-render via the `__BLOGSTORE_VIEWS__`
            // placeholder; the cached HTML must stay identical across requests.
            views: 0,
            created_at: post.created_at,
            updated_at: post.updated_at,
        };

        let ctx = PostPageContext {
            base: base_ctx(&state),
            post: detail,
        };

        state
            .templates
            .render("post.html", &ctx)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await?;

    // Swap the live view count into the placeholder stored in the cached HTML
    // (the cache keeps the placeholder so every response reflects the latest count).
    let html = html.replace("__BLOGSTORE_VIEWS__", &views.to_string());

    Ok(([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html))
}

/// `GET {BASE_URL}/tags/{tag_slug}` — Posts filtered by tag.
pub async fn tag_handler(
    State(state): State<Arc<AppState>>,
    Path(tag_slug): Path<String>,
    Query(params): Query<PaginationParams>,
) -> Result<impl IntoResponse, StatusCode> {
    let page = params.page.unwrap_or(1).max(1);
    let per_page = 10i64;

    let cache_key_str = cache_key(&state.base_url, &format!("/tags/{tag_slug}?page={page}"));

    let html = cached_html(&state.html_cache, &cache_key_str, async {
        let result = db::get_posts_by_tag(&state.db, &tag_slug, "published", page, per_page)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        // Get tag name for display
        let tag_name = result
            .items
            .first()
            .and_then(|p| p.tags.first())
            .cloned()
            .unwrap_or_else(|| tag_slug.clone());

        let ctx = TagPageContext {
            base: base_ctx(&state),
            tag_name,
            posts: result.items,
            page,
            total_pages: total_pages(result.total, per_page),
            has_next: page < total_pages(result.total, per_page),
            has_prev: page > 1,
        };

        state
            .templates
            .render("tag.html", &ctx)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await?;

    Ok(([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html))
}

/// `GET {BASE_URL}/archive` — Full post archive.
pub async fn archive_handler(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, StatusCode> {
    let cache_key_str = cache_key(&state.base_url, "/archive");

    let html = cached_html(&state.html_cache, &cache_key_str, async {
        // Fetch all published posts for archive
        let result = db::list_posts(&state.db, "published", 1, 10000)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let ctx = ArchiveContext {
            base: base_ctx(&state),
            posts: result.items,
        };

        state
            .templates
            .render("archive.html", &ctx)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await?;

    Ok(([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html))
}

/// `GET {BASE_URL}/api/files/{file_id}` — Serve uploaded files (images, etc.).
pub async fn get_file_handler(
    State(state): State<Arc<AppState>>,
    Path(file_id): Path<String>,
) -> Result<impl IntoResponse, StatusCode> {
    let file = db::get_file(&state.db, &file_id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    let (data, _) = state
        .storage
        .get(&file.object_key)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, file.mimetype.parse().unwrap());
    headers.insert(
        header::CACHE_CONTROL,
        "public, max-age=86400".parse().unwrap(),
    );

    Ok((headers, data))
}
