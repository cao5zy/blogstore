# ADR-0009: Static Site Hosting

**Status:** Accepted  
**Date:** 2026-08-28  
**Revised:** 2026-08-29 — `default_retention_days` / `retention_days` changed from integer days to float days (fractional days supported, internally rounded to whole seconds; NaN/±inf explicitly rejected); retention lower bound tightened to at least 1 minute (1/1440 day) so the value never rounds to 0 seconds.  
**Tags:** static-site, storage, api, cli, security

## Context

BlogStore needs a way to host short-lived static websites (HTML + referenced assets) so that users can upload a folder or zip archive and receive a public URL. The feature must be safe, configurable, and fit the existing storage/auth/route model without changing core abstractions.

## Decision

### 1. Storage Layout

Static sites are stored in MinIO/S3 and tracked in SQLite:

- Object keys: `{prefix}/{site_uuid}/{relative_path}`
  - `prefix` is configured via `[static_sites] prefix` and defaults to `__static__files`.
  - `site_uuid` is a fresh UUID for each upload.
  - `relative_path` is the path inside the stripped entry level (no renaming).
- New database tables:
  - `static_sites(id, entry, created_at, expires_at)`
  - `static_site_files(site_id, relative_path, object_key, size, mimetype)` with `ON DELETE CASCADE` on `site_id`.
- The existing `StorageBackend` trait is **not** changed (still `put`/`get`/`delete` only). Site deletion walks the DB records and deletes each object by its recorded key.

### 2. Upload Protocol

`POST /api/static-sites` accepts `multipart/form-data`:

| Field | Required | Description |
|-------|----------|-------------|
| `file` | yes | A zip archive containing the static site |
| `entry` | no | Root-level HTML filename to serve as the entry point |
| `retention_days` | no | Override the default retention in days (float between 1 minute (1/1440 day) and 365 days; fractional days like 0.5 = 12 hours are rounded to whole seconds) |

Response `200 OK`:

```json
{
  "id": "uuid",
  "url": "/__static__files/uuid/index.html",
  "entry": "index.html",
  "expires_at": "2026-09-04T00:00:00+00:00"
}
```

The `url` field is a server-relative path. The CLI joins it with the configured server origin to display an absolute URL. When `base_url` is set the path includes that prefix (e.g. `/blog-store/__static__files/uuid/index.html`).

The CLI zips local folders before sending; the wire format is always a single zip.

### 3. Entry-Level Resolution

After unzipping, the handler drills down level by level and strips everything above the **first directory level that contains files**. That level becomes the URL root under `/{uuid}/`.

Example: a zip containing `mysite/dist/index.html` and `mysite/dist/assets/x.css` is served at:

```
/{prefix}/{uuid}/index.html
/{prefix}/{uuid}/assets/x.css
```

No file renaming occurs.

### 4. Entry File Selection

At the resolved entry level:

- Exactly one `.html` / `.htm` file (case-insensitive) → auto-selected.
- Two or more HTML files → `entry` parameter required; reject and list candidates if missing.
- Zero HTML files → reject.

`entry` validation:

- Root-level filename only (no subdirectory paths).
- Must exist and be an HTML file.
- Rejects `..`, absolute paths, missing files, and non-HTML files.

### 5. Retention

- Config `default_retention_days = 7.0` (float days).
- Per-upload override via `retention_days`, validated to a finite float of at least 1 minute (1/1440 day) and at most 365.0 days; fractional values are allowed (e.g. 0.5 = 12 hours), NaN/±inf are explicitly rejected.
- Days are converted to whole seconds with `(days * 86_400).round()` and applied via `chrono::Duration::try_seconds`; a conversion overflow is surfaced as an error instead of panicking.
- No "never expire" option.

### 6. Lazy Expiry

- `expires_at = created_at + retention_days` (rounded to whole seconds) is fixed at upload time.
- No background thread or process is used.
- Every request to `/{prefix}/{site_id}/*` checks expiry.
- If expired:
  1. Delete the DB record first (atomic arbiter for concurrent requests).
  2. Best-effort delete MinIO objects; failures are logged only.
  3. Return `410 Gone` with a minimal HTML body: "This resource has expired and was removed."
- Unknown `site_id` → `404 Not Found` JSON `ApiError`.

### 7. Management Endpoint

- `DELETE /api/static-sites/{site_id}` is auth-protected.
- Deletes the DB record and the associated MinIO objects.
- Returns `204 No Content` with an empty body.
- No list endpoint (YAGNI).

### 8. Security

- Static site responses carry:
  - `Content-Security-Policy: sandbox allow-scripts allow-forms allow-popups` (no `allow-same-origin`).
  - Existing global headers: `X-Content-Type-Options: nosniff` and `Referrer-Policy: strict-origin-when-cross-origin`.
- Zip extraction safety:
  - `enclosed_name()` traversal guard.
  - Reject entries containing `..`, absolute paths, or symlinks.
  - Enforced limits (abort if exceeded):
    - `max_total_size_mb` default `200`
    - `max_files` default `1000`
  - The zip package itself is bounded by the existing 50 MB body limit.

### 9. Configuration

New `[static_sites]` config section:

```toml
[static_sites]
prefix = "__static__files"      # single segment, no "/"
default_retention_days = 7.0    # float days, ≥ 1 minute (1/1440 day) and ≤ 365 (fractional allowed)
max_total_size_mb = 200        # total unpacked size
max_files = 1000               # max files per archive
```

Startup validation:

- `prefix` is non-empty, contains no `/`, and must not collide with reserved top-level segments: `posts`, `tags`, `archive`, `api`, `static`.
- `default_retention_days` is a finite float of at least 1 minute (1/1440 day) and at most 365.0 days.
- On validation failure the server refuses to start and logs the config key, value, and violated rule.

### 10. Serve Routes

Public routes (nested under `base_url` like all others):

```
GET /{prefix}/{site_id}/{*path}
GET /{prefix}/{site_id}
GET /{prefix}/{site_id}/
```

- `/{prefix}/{site_id}` and the trailing-slash variant serve the entry file with `200 OK` (no redirect).
- Response headers:
  - `Cache-Control: public, max-age=3600`
  - Correct `Content-Type` from the recorded mimetype.
- These routes are **not** cached by the moka HTML cache (that cache is page-handler-local).

### 11. CLI Command

```bash
blogstore-cli upload-site <path> [--entry <filename>] [--retention-days <days>]
```

- `path` may be a folder or a `.zip`; auto-detected.
- Folders are zipped locally before upload (symlinks skipped with a warning).
- Reuses existing `--server` and `--api-key` flags.
- Prints the absolute URL by joining the CLI's configured server origin with the path returned by the server.

### 12. Test Attribution

- `core`: table schemas, CRUD helpers, and model tests.
- `server`: integration tests in `tests/static_sites.rs`, including expiry via direct DB row manipulation.
- `cli`: zip-building logic and mock-server upload tests.

## Alternatives Considered

### Background cleanup thread vs lazy expiry

A background task could delete expired sites periodically. We chose lazy expiry because it requires no extra process/thread, keeps the implementation simple, and naturally handles concurrent requests by using the DB delete as an atomic arbiter. The trade-off is slightly higher latency on the first expired request and delayed reclamation of MinIO space until a request (or management delete) triggers cleanup.

### StorageBackend trait extension with list/scan vs per-key delete via DB records

We considered adding `list_objects_with_prefix` to `StorageBackend` so site deletion could scan and delete all objects under `{prefix}/{uuid}/`. This would require every backend to support prefix listing and would complicate the trait. Instead we record each object's key in `static_site_files` and delete them individually, preserving the existing `put`/`get`/`delete` contract.

### Folder upload via multipart vs zip-only wire

We considered letting the CLI upload a folder as multiple multipart parts with relative paths. This complicates the server (path parsing per part, ordering, directory reconstruction) and the API contract. Requiring a single zip on the wire keeps the server handler simple and makes the API easy to call from curl or AI agents.

## Consequences

- Pro: Static sites reuse the existing MinIO/SQLite stack with no new infrastructure.
- Pro: The `StorageBackend` trait remains small and backend-agnostic.
- Pro: Lazy expiry eliminates background processes and simplifies deployment.
- Pro: Zip-only wire format keeps the multipart API small and tool-friendly.
- Con: Expired sites occupy MinIO space until a request or explicit delete triggers cleanup.
- Con: All static assets are proxied through the application server, adding one hop and CPU overhead for every asset.
- Con: The CSP sandbox (without `allow-same-origin`) means hosted pages cannot access the blog's same-origin APIs, cookies, or local storage, which limits embedded apps but protects the main site.
- Con: `410 Gone` responses indicate the resource expired here; clients should treat it as permanent removal for that URL.
