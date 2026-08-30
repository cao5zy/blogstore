pub mod auth;
pub mod config;
pub mod handlers;
pub mod state;
pub mod static_files;

use std::sync::Arc;

use axum::{
    extract::DefaultBodyLimit,
    middleware,
    routing::{delete, get, patch, post, put},
    Router,
};
use tower_http::set_header::SetResponseHeaderLayer;

pub use crate::auth::hash_api_key;
pub use crate::state::AppState;

/// Build the full Axum router with public and protected routes.
///
/// If `base_url` is set (non-empty), all routes are nested under that prefix.
/// This enables sub-path deployment behind a reverse proxy that preserves paths.
/// When `base_url` is empty (default), routes are at root — suitable for local dev
/// or when the proxy strips the prefix.
pub fn create_app(state: Arc<AppState>) -> Router {
    let base_url = state.base_url.clone();
    let static_prefix = state.static_sites.prefix.clone();

    let mut public_routes = Router::new()
        .route("/", get(handlers::pages::index_handler))
        .route("/posts/{slug}", get(handlers::pages::post_handler))
        .route("/tags/{tag_slug}", get(handlers::pages::tag_handler))
        .route("/archive", get(handlers::pages::archive_handler))
        .route("/atom.xml", get(handlers::feed::atom_handler))
        .route("/feed.xml", get(handlers::feed::feed_handler))
        .route("/sitemap.xml", get(handlers::feed::sitemap_handler))
        .route(
            "/api/files/{file_id}",
            get(handlers::pages::get_file_handler),
        )
        .route("/static/{*path}", get(static_files::static_file_handler))
        .route(
            &format!("/{p}/{{site_id}}", p = static_prefix),
            get(handlers::static_sites::serve_static_site_entry_handler),
        )
        .route(
            &format!("/{p}/{{site_id}}/", p = static_prefix),
            get(handlers::static_sites::serve_static_site_entry_handler),
        )
        .route(
            &format!("/{p}/{{site_id}}/{{*path}}", p = static_prefix),
            get(handlers::static_sites::serve_static_site_file_handler),
        );

    let mut protected_routes = Router::new()
        .route("/api/posts", post(handlers::posts::create_post_handler))
        .route("/api/posts/{slug}", get(handlers::posts::get_post_handler))
        .route(
            "/api/posts/{slug}",
            put(handlers::posts::update_post_handler),
        )
        .route(
            "/api/posts/{slug}",
            delete(handlers::posts::delete_post_handler),
        )
        .route(
            "/api/posts/{slug}/publish",
            patch(handlers::posts::publish_post_handler),
        )
        .route("/api/files", post(handlers::posts::upload_file_handler))
        .route(
            "/api/files/{file_id}",
            delete(handlers::posts::delete_file_handler),
        )
        .route(
            "/api/static-sites",
            post(handlers::static_sites::upload_static_site_handler),
        )
        .route(
            "/api/static-sites/{site_id}",
            delete(handlers::static_sites::delete_static_site_handler),
        );

    // When public_list is enabled, GET /api/posts is served without auth
    // (and forced to status=published inside the handler). Otherwise it
    // stays behind the API-key middleware as before.
    if state.public_list {
        public_routes = public_routes.route("/api/posts", get(handlers::posts::list_posts_handler));
    } else {
        protected_routes =
            protected_routes.route("/api/posts", get(handlers::posts::list_posts_handler));
    }

    let protected_routes = protected_routes.route_layer(middleware::from_fn_with_state(
        state.clone(),
        auth::require_api_key,
    ));

    let app = Router::new()
        .merge(public_routes)
        .merge(protected_routes)
        .with_state(state)
        .layer(DefaultBodyLimit::max(50 * 1024 * 1024)) // 50 MB for file uploads
        .layer(SetResponseHeaderLayer::overriding(
            axum::http::header::X_CONTENT_TYPE_OPTIONS,
            axum::http::HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            axum::http::header::REFERRER_POLICY,
            axum::http::HeaderValue::from_static("strict-origin-when-cross-origin"),
        ));

    // Nest all routes under base_url when deployed at a sub-path.
    // When empty (local dev / proxy strips prefix), serve at root.
    if base_url.is_empty() {
        app
    } else {
        Router::new().nest(&base_url, app)
    }
}
