use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::Utc;
use uuid::Uuid;

use blogstore_core::db;
use blogstore_core::models::*;
use blogstore_core::rendering::{generate_excerpt, parse_frontmatter, slugify};

use crate::state::AppState;

/// Invalidate entire HTML cache after any write operation.
fn invalidate_cache(state: &AppState) {
    state.html_cache.invalidate_all();
}

/// Shared logic: save tags and link files for a post.
async fn save_post_relations(
    db: &sqlx::SqlitePool,
    post_id: &str,
    tags: &[String],
    file_ids: &[String],
) -> Result<(), (StatusCode, Json<ApiError>)> {
    if !tags.is_empty() {
        db::set_post_tags(db, post_id, tags).await.map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("internal_error", &e.to_string())),
            )
        })?;
    }
    for file_id in file_ids {
        db::link_post_file(db, post_id, file_id)
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ApiError::new("internal_error", &e.to_string())),
                )
            })?;
    }
    Ok(())
}

/// `POST {BASE_URL}/api/posts` — Create a new post (multipart: markdown + files).
pub async fn create_post_handler(
    State(state): State<Arc<AppState>>,
    // We use Json body with embedded file references for simplicity.
    // The multipart approach is handled via a separate endpoint flow:
    //   1. POST /api/files to upload images → get file_ids
    //   2. POST /api/posts with Json body containing file references
    //
    // For CLI convenience, we also support the JSON payload directly
    // with the file_ids already resolved from a prior upload step.
    Json(payload): Json<CreatePostPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    let now = Utc::now().to_rfc3339();
    let post_id = Uuid::new_v4().to_string();

    // Parse frontmatter from content if present
    let (fm, body) = parse_frontmatter(&payload.content);

    let title = payload.title.or(fm.title).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiError::new("validation_error", "Missing title")),
        )
    })?;

    let slug = payload
        .slug
        .or(fm.slug)
        .or_else(|| fm.aliases.and_then(|a| a.into_iter().next()))
        .unwrap_or_else(|| slugify(&title));

    // Check slug uniqueness
    if db::post_exists_by_slug(&state.db, &slug)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("internal_error", &e.to_string())),
            )
        })?
    {
        return Err((
            StatusCode::CONFLICT,
            Json(ApiError::new(
                "conflict",
                format!("Post with slug '{slug}' already exists"),
            )),
        ));
    }

    let excerpt = payload
        .excerpt
        .or(fm.excerpt)
        .unwrap_or_else(|| generate_excerpt(&body, 150));
    let tags = payload.tags.or(fm.tags).unwrap_or_default();
    let is_draft = payload.draft.or(fm.draft).unwrap_or(false);
    let status = if is_draft { "draft" } else { "published" };

    let post = Post {
        id: post_id.clone(),
        slug: slug.clone(),
        title,
        content: body,
        excerpt,
        status: status.to_string(),
        created_at: now.clone(),
        updated_at: now,
    };

    db::create_post(&state.db, &post).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError::new("internal_error", &e.to_string())),
        )
    })?;

    save_post_relations(&state.db, &post_id, &tags, &payload.file_ids).await?;

    invalidate_cache(&state);

    Ok((
        StatusCode::CREATED,
        Json(CreatePostResponse {
            slug,
            title: post.title,
            status: post.status,
        }),
    ))
}

/// `PUT {BASE_URL}/api/posts/{slug}` — Update an existing post.
pub async fn update_post_handler(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
    Json(payload): Json<UpdatePostPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    let existing = db::get_post_by_slug(&state.db, &slug)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("internal_error", &e.to_string())),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(ApiError::new("not_found", "Post not found")),
            )
        })?;

    let now = Utc::now().to_rfc3339();
    let (fm, body) = if let Some(content) = &payload.content {
        let (fm, body) = parse_frontmatter(content);
        (fm, body)
    } else {
        (Default::default(), existing.content)
    };

    let title = payload.title.or(fm.title).unwrap_or(existing.title);
    let excerpt = payload
        .excerpt
        .or(fm.excerpt)
        .unwrap_or_else(|| generate_excerpt(&body, 150));
    let status = match payload.draft.or(fm.draft) {
        Some(true) => "draft",
        Some(false) => "published",
        None => existing.status.as_str(),
    };

    let updated = Post {
        id: existing.id,
        slug: existing.slug,
        title,
        content: body,
        excerpt,
        status: status.to_string(),
        created_at: existing.created_at,
        updated_at: now,
    };

    db::update_post(&state.db, &updated).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError::new("internal_error", &e.to_string())),
        )
    })?;

    // Update tags if provided
    let tags = payload.tags.unwrap_or_default();

    // Clear and re-link files if new file_ids provided
    if !payload.file_ids.is_empty() {
        db::clear_post_files(&state.db, &updated.id)
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ApiError::new("internal_error", &e.to_string())),
                )
            })?;
    }

    save_post_relations(&state.db, &updated.id, &tags, &payload.file_ids).await?;

    invalidate_cache(&state);

    Ok(Json(CreatePostResponse {
        slug: updated.slug,
        title: updated.title,
        status: updated.status,
    }))
}

/// `DELETE {BASE_URL}/api/posts/{slug}` — Delete a post.
pub async fn delete_post_handler(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    let deleted = db::delete_post(&state.db, &slug).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError::new("internal_error", &e.to_string())),
        )
    })?;

    if !deleted {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiError::new("not_found", "Post not found")),
        ));
    }

    invalidate_cache(&state);

    Ok(Json(serde_json::json!({"deleted": true})))
}

/// `PATCH {BASE_URL}/api/posts/{slug}/publish` — Toggle publish status.
pub async fn publish_post_handler(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
    Json(payload): Json<PublishPayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    let status = if payload.publish {
        "published"
    } else {
        "draft"
    };
    let updated = db::set_post_status(&state.db, &slug, status)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("internal_error", &e.to_string())),
            )
        })?;

    if !updated {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiError::new("not_found", "Post not found")),
        ));
    }

    invalidate_cache(&state);

    Ok(Json(serde_json::json!({"slug": slug, "status": status})))
}

/// `GET {BASE_URL}/api/posts/{slug}` — Get a single post in JSON.
pub async fn get_post_handler(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    let post = db::get_post_by_slug(&state.db, &slug)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("internal_error", &e.to_string())),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(ApiError::new("not_found", "Post not found")),
            )
        })?;

    let tags = db::get_post_tags_by_slug(&state.db, &slug)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("internal_error", &e.to_string())),
            )
        })?;

    // Render markdown to HTML for display
    let content_html = blogstore_core::rendering::render_markdown(&post.content);
    let base_url = &state.base_url;
    let content_html = content_html.replace("/api/files/", &format!("{}/api/files/", base_url));

    // Read-only views: the management/API channel must never count a visit.
    // The post is known to exist (checked above), so any None/Err degrades to 0.
    let views = db::get_post_views(&state.db, &slug)
        .await
        .ok()
        .flatten()
        .unwrap_or(0);

    let detail = PostDetail {
        slug: post.slug,
        title: post.title,
        content: content_html,
        raw_content: post.content,
        excerpt: post.excerpt,
        status: post.status,
        tags,
        views,
        created_at: post.created_at,
        updated_at: post.updated_at,
    };

    Ok(Json(detail))
}

/// `GET {BASE_URL}/api/posts` — List posts (JSON).
pub async fn list_posts_handler(
    State(state): State<Arc<AppState>>,
    Query(params): Query<ListPostsParams>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    let page = params.page.unwrap_or(1).max(1);
    let per_page = params.per_page.unwrap_or(20).min(100);
    let status = if state.public_list {
        // Public access: never expose drafts, ignore any `status` query param
        "published"
    } else {
        params.status.as_deref().unwrap_or("published")
    };

    let result = db::list_posts(&state.db, status, page, per_page)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("internal_error", &e.to_string())),
            )
        })?;

    Ok(Json(result))
}

/// `POST {BASE_URL}/api/files` — Upload a single file, returns file_id.
pub async fn upload_file_handler(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UploadFilePayload>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    let now = Utc::now().to_rfc3339();
    let file_id = Uuid::new_v4().to_string();
    let filename = &payload.filename;
    let object_key = format!("/files/{}/{}", file_id, filename);

    // Upload to storage
    let data = base64_to_bytes(&payload.data).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiError::new("validation_error", "Invalid base64 data")),
        )
    })?;

    let mimetype = payload.mimetype.clone().unwrap_or_else(|| {
        mime_guess::from_path(filename)
            .first_or_octet_stream()
            .to_string()
    });

    state
        .storage
        .put(&object_key, &data, &mimetype)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("storage_error", &e.to_string())),
            )
        })?;

    let file_record = FileRecord {
        id: file_id.clone(),
        filename: filename.clone(),
        mimetype: mimetype.clone(),
        size: data.len() as i64,
        object_key: object_key.clone(),
        created_at: now,
    };

    db::create_file(&state.db, &file_record)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("internal_error", &e.to_string())),
            )
        })?;

    // Build the public URL
    let file_url = if state.base_url.is_empty() {
        format!("/api/files/{}", file_id)
    } else {
        format!("{}/api/files/{}", state.base_url, file_id)
    };

    Ok(Json(UploadFileResponse {
        id: file_id,
        filename: filename.clone(),
        size: data.len() as i64,
        url: file_url,
    }))
}

/// `DELETE {BASE_URL}/api/files/{file_id}` — Delete a stored file.
pub async fn delete_file_handler(
    State(state): State<Arc<AppState>>,
    Path(file_id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    let file = db::get_file(&state.db, &file_id)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("internal_error", &e.to_string())),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(ApiError::new("not_found", "File not found")),
            )
        })?;

    state.storage.delete(&file.object_key).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError::new("storage_error", &e.to_string())),
        )
    })?;

    db::delete_file_record(&state.db, &file_id)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("internal_error", &e.to_string())),
            )
        })?;

    Ok(Json(serde_json::json!({"deleted": true})))
}

// ── Payload Types ──────────────────────────────────────────────

#[derive(serde::Deserialize)]
pub struct CreatePostPayload {
    pub title: Option<String>,
    pub slug: Option<String>,
    pub content: String,
    pub excerpt: Option<String>,
    pub tags: Option<Vec<String>>,
    pub draft: Option<bool>,
    /// File IDs from prior uploads to associate with this post
    #[serde(default)]
    pub file_ids: Vec<String>,
}

#[derive(serde::Deserialize)]
pub struct UpdatePostPayload {
    pub title: Option<String>,
    pub content: Option<String>,
    pub excerpt: Option<String>,
    pub tags: Option<Vec<String>>,
    pub draft: Option<bool>,
    #[serde(default)]
    pub file_ids: Vec<String>,
}

#[derive(serde::Deserialize)]
pub struct PublishPayload {
    pub publish: bool,
}

#[derive(serde::Deserialize)]
pub struct ListPostsParams {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub status: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct UploadFilePayload {
    pub filename: String,
    /// Base64-encoded file data
    pub data: String,
    pub mimetype: Option<String>,
}

/// Decode base64 data.
fn base64_to_bytes(data: &str) -> Result<Vec<u8>, ()> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| ())
}
