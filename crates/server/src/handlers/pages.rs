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
fn cache_key(base_url: &str, path: &str) -> String {
    if base_url.is_empty() {
        path.to_string()
    } else {
        format!("{}{}", base_url, path)
    }
}

/// Get or compute cached HTML.
async fn cached_html(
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
        let result =
            db::list_posts(&state.db, "published", page, per_page)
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
) -> Result<impl IntoResponse, StatusCode> {
    let cache_key_str = cache_key(&state.base_url, &format!("/posts/{slug}"));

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
        let content_html = content_html
            .replace("/api/files/", &format!("{}/api/files/", base_url));

        let detail = PostDetail {
            slug: post.slug,
            title: post.title,
            content: content_html,
            raw_content: post.content.clone(),
            excerpt: post.excerpt,
            status: post.status,
            tags,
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

    let cache_key_str =
        cache_key(&state.base_url, &format!("/tags/{tag_slug}?page={page}"));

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
    headers.insert(
        header::CONTENT_TYPE,
        file.mimetype.parse().unwrap(),
    );
    headers.insert(
        header::CACHE_CONTROL,
        "public, max-age=86400".parse().unwrap(),
    );

    Ok((headers, data))
}
