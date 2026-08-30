use std::collections::HashSet;
use std::io::{Cursor, Read};
use std::sync::Arc;

use axum::{
    extract::{Multipart, Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use uuid::Uuid;

use blogstore_core::db;
use blogstore_core::models::{ApiError, UploadStaticSiteResponse};

use crate::state::AppState;

type HandlerResult = Result<Response, (StatusCode, Json<ApiError>)>;

fn bad_request(message: impl Into<String>) -> (StatusCode, Json<ApiError>) {
    (
        StatusCode::BAD_REQUEST,
        Json(ApiError::new("validation_error", message)),
    )
}

fn not_found(message: impl Into<String>) -> (StatusCode, Json<ApiError>) {
    (
        StatusCode::NOT_FOUND,
        Json(ApiError::new("not_found", message)),
    )
}

fn internal_error(message: impl Into<String>) -> (StatusCode, Json<ApiError>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(ApiError::new("internal_error", message)),
    )
}

fn is_html_filename(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm")
}

fn normalize_path(path: &std::path::Path) -> String {
    let mut stack = Vec::new();
    for c in path.components() {
        match c {
            std::path::Component::Normal(s) => stack.push(s.to_string_lossy().into_owned()),
            std::path::Component::ParentDir => {
                stack.pop();
            }
            _ => {}
        }
    }
    stack.join("/")
}

struct ZipFileEntry {
    rel_path: String,
    size: u64,
    data: Vec<u8>,
}

fn resolve_entry_level(paths: &[String]) -> Option<usize> {
    let parts: Vec<Vec<&str>> = paths.iter().map(|p| p.split('/').collect()).collect();
    let mut level = 0usize;
    loop {
        // If any file lives at this level, we are done.
        if parts.iter().any(|p| p.len() == level + 1) {
            return Some(level);
        }

        // Otherwise, every path must go deeper. Check how many distinct directories
        // exist at this level. Whether there is one shared directory or multiple
        // sibling directories, this level becomes the entry level; auto-detection
        // will report the accurate "no HTML file found at entry level" when needed.
        let dirs_at_level: HashSet<&str> =
            parts.iter().filter_map(|p| p.get(level)).copied().collect();
        if dirs_at_level.is_empty() {
            return None;
        }
        if dirs_at_level.len() == 1 {
            level += 1;
        } else {
            return Some(level);
        }
    }
}

/// Best-effort cleanup of partial uploads.
///
/// Delete the DB row first so cascading file rows are removed; object deletions
/// are best-effort and only logged on failure.
async fn cleanup_upload(state: &AppState, site_id: &str, object_keys: &[String]) {
    if let Err(e) = db::delete_static_site(&state.db, site_id).await {
        tracing::warn!("Failed to delete static site {site_id} during upload cleanup: {e}");
    }
    for key in object_keys {
        if let Err(e) = state.storage.delete(key).await {
            tracing::warn!("Failed to delete object {key} during upload cleanup: {e}");
        }
    }
}

fn validate_entry_param(
    entry: &str,
    entry_files: &[&ZipFileEntry],
) -> Result<String, (StatusCode, Json<ApiError>)> {
    if entry.contains('/') {
        return Err(bad_request(format!(
            r#"entry = "{entry}": must be a bare filename (no '/')"#
        )));
    }
    if entry == ".." || entry.starts_with("..") || entry.contains("..") {
        return Err(bad_request(format!(
            r#"entry = "{entry}": invalid filename"#
        )));
    }
    if !is_html_filename(entry) {
        return Err(bad_request(format!(
            r#"entry = "{entry}": must be an HTML file"#
        )));
    }

    let found = entry_files
        .iter()
        .find(|f| f.rel_path.eq_ignore_ascii_case(entry))
        .ok_or_else(|| {
            bad_request(format!(
                r#"entry = "{entry}": file not found at entry level"#
            ))
        })?;

    Ok(found.rel_path.clone())
}

fn auto_detect_entry(
    entry_files: &[&ZipFileEntry],
) -> Result<String, (StatusCode, Json<ApiError>)> {
    let htmls: Vec<&ZipFileEntry> = entry_files
        .iter()
        .filter(|f| is_html_filename(&f.rel_path))
        .copied()
        .collect();

    match htmls.len() {
        0 => Err(bad_request("no HTML file found at entry level".to_string())),
        1 => Ok(htmls[0].rel_path.clone()),
        _ => {
            let candidates: Vec<String> = htmls.iter().map(|f| f.rel_path.clone()).collect();
            Err(bad_request(format!(
                "multiple HTML files found, specify entry: {}",
                candidates.join(", ")
            )))
        }
    }
}

/// `POST {BASE_URL}/api/static-sites` — Upload a zip archive as a static site.
pub async fn upload_static_site_handler(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> HandlerResult {
    let mut zip_bytes: Option<Vec<u8>> = None;
    let mut entry_param: Option<String> = None;
    let mut retention_param: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| bad_request(format!("Invalid multipart form: {e}")))?
    {
        match field.name() {
            Some("file") => {
                let data = field
                    .bytes()
                    .await
                    .map_err(|e| bad_request(format!("Failed to read file field: {e}")))?;
                zip_bytes = Some(data.to_vec());
            }
            Some("entry") => {
                entry_param = Some(
                    field
                        .text()
                        .await
                        .map_err(|e| bad_request(format!("Failed to read entry field: {e}")))?,
                );
            }
            Some("retention_days") => {
                retention_param = Some(field.text().await.map_err(|e| {
                    bad_request(format!("Failed to read retention_days field: {e}"))
                })?);
            }
            _ => {}
        }
    }

    let zip_bytes =
        zip_bytes.ok_or_else(|| bad_request("Missing required field: file".to_string()))?;

    let retention_days = match retention_param {
        Some(s) => {
            let trimmed = s.trim();
            let parsed = trimmed.parse::<f64>().map_err(|_| {
                bad_request(format!(
                    r#"retention_days = "{trimmed}": must be a number between 1 minute and 365 days"#
                ))
            })?;
            if !parsed.is_finite() {
                return Err(bad_request(format!(
                    r#"retention_days = "{trimmed}": must be a finite number between 1 minute and 365 days"#
                )));
            }
            parsed
        }
        None => state.static_sites.default_retention_days,
    };
    if !(retention_days >= 1.0 / 1440.0 && retention_days <= 365.0) {
        return Err(bad_request(format!(
            "retention_days = {retention_days}: must be between 1 minute and 365 days"
        )));
    }

    let reader = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|e| bad_request(format!("Invalid zip archive: {e}")))?;

    let max_size = state.static_sites.max_total_size_mb * 1024 * 1024;
    let max_files = state.static_sites.max_files;
    let mut files: Vec<ZipFileEntry> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut total_size: u64 = 0;

    for i in 0..archive.len() {
        let file = archive
            .by_index(i)
            .map_err(|e| bad_request(format!("Cannot read zip entry: {e}")))?;

        if file.is_dir() {
            continue;
        }

        if file.is_symlink() {
            return Err(bad_request(format!(
                "Zip entry is a symlink: {}",
                file.name()
            )));
        }

        let path = match file.enclosed_name() {
            Some(p) => normalize_path(&p),
            None => {
                return Err(bad_request(format!(
                    "Zip entry has an invalid path: {}",
                    file.name()
                )))
            }
        };

        if seen.contains(&path) {
            return Err(bad_request(format!("Duplicate zip entry path: {path}")));
        }
        seen.insert(path.clone());

        if files.len() >= max_files {
            return Err(bad_request(format!(
                "Zip contains more than {} files",
                max_files
            )));
        }

        let budget = max_size.saturating_sub(total_size);
        let mut data = Vec::new();
        let limit = budget.saturating_add(1);
        file.take(limit)
            .read_to_end(&mut data)
            .map_err(|e| bad_request(format!("Failed to read zip entry {path}: {e}")))?;

        if (data.len() as u64) > budget {
            return Err(bad_request(format!(
                "Total uncompressed size exceeds limit of {} MB",
                state.static_sites.max_total_size_mb
            )));
        }

        let size = data.len() as u64;
        total_size += size;

        files.push(ZipFileEntry {
            rel_path: path,
            size,
            data,
        });
    }

    if files.is_empty() {
        return Err(bad_request(
            "Empty zip archive: no file entries".to_string(),
        ));
    }

    // Determine the entry level within the zip tree.
    let paths: Vec<String> = files.iter().map(|f| f.rel_path.clone()).collect();
    let prefix_len = resolve_entry_level(&paths)
        .ok_or_else(|| bad_request("no HTML entry found".to_string()))?;

    for f in &mut files {
        let parts: Vec<&str> = f.rel_path.split('/').collect();
        f.rel_path = parts[prefix_len..].join("/");
    }

    let entry_files: Vec<&ZipFileEntry> =
        files.iter().filter(|f| !f.rel_path.contains('/')).collect();

    let entry_filename = match entry_param {
        Some(entry) => validate_entry_param(&entry, &entry_files)?,
        None => auto_detect_entry(&entry_files)?,
    };

    let site = db::create_static_site(&state.db, &entry_filename, retention_days)
        .await
        .map_err(|e| internal_error(e.to_string()))?;

    let cfg_prefix = &state.static_sites.prefix;
    let mut uploaded_keys: Vec<String> = Vec::new();

    for f in &files {
        let object_key = format!("{}/{}/{}", cfg_prefix, site.id, f.rel_path);
        let mimetype = mime_guess::from_path(&f.rel_path)
            .first_or_octet_stream()
            .to_string();

        if let Err(e) = state.storage.put(&object_key, &f.data, &mimetype).await {
            cleanup_upload(&state, &site.id, &uploaded_keys).await;
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new("storage_error", e.to_string())),
            ));
        }
        uploaded_keys.push(object_key.clone());

        if let Err(e) = db::create_static_site_file(
            &state.db,
            &site.id,
            &f.rel_path,
            &object_key,
            f.size as i64,
            &mimetype,
        )
        .await
        {
            cleanup_upload(&state, &site.id, &uploaded_keys).await;
            return Err(internal_error(e.to_string()));
        }
    }

    let url = if state.base_url.is_empty() {
        format!("/{}/{}/{}", cfg_prefix, site.id, entry_filename)
    } else {
        format!(
            "{}/{}/{}/{}",
            state.base_url, cfg_prefix, site.id, entry_filename
        )
    };

    Ok((
        StatusCode::OK,
        Json(UploadStaticSiteResponse {
            id: site.id,
            url,
            entry: entry_filename,
            expires_at: site.expires_at,
        }),
    )
        .into_response())
}

fn generic_internal_error() -> (StatusCode, Json<ApiError>) {
    internal_error("Internal server error")
}

async fn serve_static_site(
    state: &AppState,
    site_id_str: &str,
    path: Option<&str>,
) -> HandlerResult {
    let _ = Uuid::parse_str(site_id_str).map_err(|_| not_found("Site not found".to_string()))?;

    let site = db::get_static_site(&state.db, site_id_str)
        .await
        .map_err(|e| {
            tracing::error!("Failed to load static site {site_id_str}: {e}");
            generic_internal_error()
        })?
        .ok_or_else(|| not_found("Site not found".to_string()))?;

    let expires_at = DateTime::parse_from_rfc3339(&site.expires_at)
        .map_err(|e| {
            tracing::error!("Invalid expires_at for static site {site_id_str}: {e}");
            generic_internal_error()
        })?
        .with_timezone(&Utc);

    if Utc::now() >= expires_at {
        // Fetch file rows before deleting the site so we can clean up storage.
        let files = db::get_static_site_files(&state.db, site_id_str)
            .await
            .map_err(|e| {
                tracing::error!("Failed to load static site files for {site_id_str}: {e}");
                generic_internal_error()
            })?;

        let deleted = db::delete_static_site(&state.db, site_id_str)
            .await
            .map_err(|e| {
                tracing::error!("Failed to delete expired static site {site_id_str}: {e}");
                generic_internal_error()
            })?;

        if !deleted {
            return Err(not_found("Site not found".to_string()));
        }

        for f in files {
            if let Err(e) = state.storage.delete(&f.object_key).await {
                tracing::warn!(
                    "Failed to delete object {} during expiry cleanup: {}",
                    f.object_key,
                    e
                );
            }
        }

        let body = "<html><body><h1>410 Gone</h1><p>This resource has expired and was removed.</p></body></html>";
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            "text/html; charset=utf-8".parse().unwrap(),
        );
        return Ok((StatusCode::GONE, headers, body.as_bytes().to_vec()).into_response());
    }

    let relative_path = path
        .map(|p| p.to_string())
        .unwrap_or_else(|| site.entry.clone());
    let files = db::get_static_site_files(&state.db, site_id_str)
        .await
        .map_err(|e| {
            tracing::error!("Failed to load static site files for {site_id_str}: {e}");
            generic_internal_error()
        })?;

    let file = files
        .iter()
        .find(|f| f.relative_path == relative_path)
        .ok_or_else(|| not_found("File not found".to_string()))?;

    let (data, _) = state
        .storage
        .get(&file.object_key)
        .await
        .map_err(|_| not_found("File not found".to_string()))?;

    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, file.mimetype.parse().unwrap());
    headers.insert(
        header::CACHE_CONTROL,
        "public, max-age=3600".parse().unwrap(),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        "sandbox allow-scripts allow-forms allow-popups"
            .parse()
            .unwrap(),
    );

    Ok((headers, data).into_response())
}

/// `GET /{prefix}/{site_id}` and `GET /{prefix}/{site_id}/`.
pub async fn serve_static_site_entry_handler(
    State(state): State<Arc<AppState>>,
    Path(site_id): Path<String>,
) -> HandlerResult {
    serve_static_site(&state, &site_id, None).await
}

/// `GET /{prefix}/{site_id}/{*path}`.
pub async fn serve_static_site_file_handler(
    State(state): State<Arc<AppState>>,
    Path((site_id, path)): Path<(String, String)>,
) -> HandlerResult {
    serve_static_site(&state, &site_id, Some(&path)).await
}

/// `DELETE {BASE_URL}/api/static-sites/{site_id}` — Delete a static site.
pub async fn delete_static_site_handler(
    State(state): State<Arc<AppState>>,
    Path(site_id): Path<String>,
) -> HandlerResult {
    let _ = Uuid::parse_str(&site_id).map_err(|_| not_found("Site not found".to_string()))?;

    let files = db::get_static_site_files(&state.db, &site_id)
        .await
        .map_err(|e| internal_error(e.to_string()))?;

    let deleted = db::delete_static_site(&state.db, &site_id)
        .await
        .map_err(|e| internal_error(e.to_string()))?;

    if !deleted {
        return Err(not_found("Site not found".to_string()));
    }

    for f in files {
        if let Err(e) = state.storage.delete(&f.object_key).await {
            tracing::warn!(
                "Failed to delete object {} during static site delete: {}",
                f.object_key,
                e
            );
        }
    }

    Ok(StatusCode::NO_CONTENT.into_response())
}
