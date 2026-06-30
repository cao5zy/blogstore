use std::sync::Arc;

use axum::{
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};

use crate::state::AppState;

/// Hash an API key for storage/comparison.
pub fn hash_api_key(key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());
    hex::encode(hasher.finalize())
}

/// Middleware that checks `Authorization: Bearer <key>` on API routes.
pub async fn require_api_key(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let auth_header = request
        .headers()
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string());

    match auth_header {
        Some(key) => {
            let hash = hash_api_key(&key);
            if state.api_key_hash == hash {
                return next.run(request).await;
            }

            // Fallback: also check api_keys table
            match blogstore_core::db::verify_api_key(&state.db, &hash).await {
                Ok(true) => next.run(request).await,
                Ok(false) => unauthorized("Invalid API key"),
                Err(e) => {
                    tracing::error!("Auth DB error: {e}");
                    internal_error()
                }
            }
        }
        None => unauthorized("Missing Authorization header"),
    }
}

fn unauthorized(msg: &str) -> Response {
    let body = serde_json::to_string(&blogstore_core::models::ApiError::new(
        "unauthorized",
        msg,
    ))
    .unwrap();
    (
        StatusCode::UNAUTHORIZED,
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        body,
    )
        .into_response()
}

fn internal_error() -> Response {
    let body = serde_json::to_string(&blogstore_core::models::ApiError::new(
        "internal_error",
        "Authentication service unavailable",
    ))
    .unwrap();
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        body,
    )
        .into_response()
}
