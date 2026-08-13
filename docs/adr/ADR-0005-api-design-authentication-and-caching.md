# ADR-0005: API Design, Authentication, and Caching

**Status:** Accepted  
**Date:** 2026-06-30  
**Tags:** api, auth, caching

## Context

BlogStore exposes a public HTML interface for readers and a JSON API for the CLI tool. Write operations need to be authenticated. Frequently accessed pages should be cached to reduce database and rendering load.

## Decision

### Route Design

Two route groups:

**Public routes** (no authentication):

| Method | Path | Handler | Description |
|--------|------|---------|-------------|
| GET | `/` | `index_handler` | Paginated homepage |
| GET | `/posts/{slug}` | `post_handler` | Single post page |
| GET | `/tags/{tag_slug}` | `tag_handler` | Posts by tag |
| GET | `/archive` | `archive_handler` | Full post list |
| GET | `/api/files/{file_id}` | `get_file_handler` | File serving (images) |
| GET | `/static/{*path}` | `static_file_handler` | CSS and static assets |

**Protected routes** (require API key):

| Method | Path | Handler | Description |
|--------|------|---------|-------------|
| POST | `/api/posts` | `create_post_handler` | Create post |
| GET | `/api/posts` | `list_posts_handler` | List posts (JSON) |
| GET | `/api/posts/{slug}` | `get_post_handler` | Get post (JSON) |
| PUT | `/api/posts/{slug}` | `update_post_handler` | Update post |
| DELETE | `/api/posts/{slug}` | `delete_post_handler` | Delete post |
| PATCH | `/api/posts/{slug}/publish` | `publish_post_handler` | Publish/unpublish |
| POST | `/api/files` | `upload_file_handler` | Upload file |
| DELETE | `/api/files/{file_id}` | `delete_file_handler` | Delete file |

### Authentication: Bearer Token with SHA-256 Hashing

- Single API key configured via `auth.api_key` in config or `BLOGSTORE__AUTH__API_KEY` env var.
- On startup, the key is hashed with SHA-256 and stored in both:
  - In-memory `api_key_hash` field in AppState.
  - `api_keys` database table (via `seed_api_key`).
- Middleware checks `Authorization: Bearer <key>` header:
  1. Hash the incoming key.
  2. Compare against in-memory hash (fast path).
  3. Fallback: verify against `api_keys` table (supports multiple keys in future).
- Returns `401 Unauthorized` with JSON error body if missing or invalid.

### HTML Caching: moka

- [moka](https://github.com/moka-rs/moka) (v0.12) — high-performance concurrent cache.
- Configuration: `max_capacity: 200` entries, `ttl_seconds: 3600` (1 hour).
- Cache key: request path (relative to BASE_URL).
- Cache is per-page — each URL path is a separate cache entry.
- **Global invalidation** on any write operation (create/update/delete/publish):
  - `cache.invalidate_all()` is called after every successful write handler.
  - This ensures readers always see up-to-date content.
- Cache is shared across all threads via `Arc<Cache<String, String>>`.

### Error Response Format

All API errors return JSON:

```json
{
  "error": "not_found",
  "message": "Post not found"
}
```

### Security Headers

- `X-Content-Type-Options: nosniff` — prevents MIME sniffing.
- `Referrer-Policy: strict-origin-when-cross-origin` — controls referrer data.

### Error Handling

- `thiserror` for domain errors in `blogstore-core`.
- `anyhow` for server and CLI error propagation.
- `tracing` for structured logging throughout.
- Handlers return `Result<impl IntoResponse, (StatusCode, Json<ApiError>)>` for consistent error responses.

## Consequences

- Pro: Fast auth path (in-memory hash comparison, no DB query on most requests).
- Pro: Cache invalidation is simple and correct — no stale HTML.
- Pro: moka is async-aware and works well with Tokio.
- Pro: Consistent error format simplifies CLI error handling.
- Pro: Security headers add basic protection at no cost.
- Con: Single API key limits flexibility (no per-user keys).
- Con: Global cache invalidation is blunt — all pages are invalidated on any write.
- Con: 200 cache entries may need tuning for large blogs with many pages.
