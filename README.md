# BlogStore

A self-hosted blog engine built with Rust. Write posts in Obsidian (or any Markdown editor), upload via CLI, and serve fast SSR HTML pages.

**Tech Stack:** Rust · Axum · SQLite · MinIO · minijinja · comrak

Home Site: [CraftAidHub](https://www.craftaidhub.com/)
Demo: [CraftAidHub-blogstore](https://www.craftaidhub.com/blog-store)
面向非技术用户的介绍: [写博客最难的不是写](https://www.craftaidhub.com/blog-store/posts/%E5%86%99%E5%8D%9A%E5%AE%A2%E6%9C%80%E9%9A%BE%E7%9A%84%E4%B8%8D%E6%98%AF%E5%86%99)

---

## Features

- **Obsidian-first workflow** — upload `.md` files with YAML frontmatter, images handled automatically
- **SSR HTML** — server-side rendered pages with no JavaScript framework
- **Dark mode** — responsive theme with `prefers-color-scheme` support
- **Markdown with GFM** — tables, task lists, footnotes, strikethrough, autolink
- **Draft/published workflow** — write in private, publish when ready
- **SEO** — Open Graph tags, JSON-LD structured data, clean URLs
- **Image hosting** — files stored in MinIO/S3, served through the app
- **Static site hosting** — upload a folder or zip of HTML + assets and get a public URL with automatic expiry
- **CLI tool** — full content management from the terminal
- **Pagination** — configurable post listing with page navigation
- **View counts** — post pages show an "opened N times" footer block (pure SSR, no JS)
- **Atom feed & sitemap** — `/atom.xml` (alias `/feed.xml`) for feed readers, `/sitemap.xml` for search engines, with auto-discovery link and a visible footer subscription link on every page

---

## Architecture

```
┌─────────────┐     ┌───────────────┐     ┌──────────────┐
│  Browser    │────▶│  blogstore-   │────▶│  SQLite      │
│  (Readers)  │     │  server       │     │  (data.db)   │
└─────────────┘     │  (Axum HTTP)  │     └──────────────┘
                    │               │────▶┌──────────────┐
┌─────────────┐     │  HTML pages   │     │  MinIO       │
│  CLI        │────▶│  + JSON API   │     │  (files)     │
│  (Authors)  │     └───────────────┘     └──────────────┘
└─────────────┘
```

The project is a Rust workspace with three crates:

| Crate              | Purpose                                                         |
| ------------------ | --------------------------------------------------------------- |
| `blogstore-core`   | Shared domain: models, database, rendering, storage abstraction |
| `blogstore-server` | Axum HTTP server: HTML pages + JSON API                         |
| `blogstore-cli`    | CLI tool: upload, publish, manage posts                         |

---

## Quick Start

### Prerequisites

- Rust 1.93+ (for building from source)
- Docker (for running MinIO via the development script)

### Setup

```bash
git clone <repository-url> && cd blogstore

# Build everything
cargo build

# Create config file (edit api_key and other settings)
cp blogstore.example.toml blogstore.toml
```

### Start the Development Environment

```bash
./scripts/local-dev.sh
```

This starts MinIO (in Docker) + blogstore Server (via `cargo run`).  
On first launch it creates `data/blogstore.db` automatically.  
Press `Ctrl+C` to stop both.

Visit `http://localhost:8080` — you'll see the (empty) blog homepage.

### Upload Your First Post

```bash
# Create a markdown file
cat > hello.md << 'EOF'
---
title: Hello World
tags: [rust, blog]
date: 2026-07-21
---

# Hello World

This is my first post on **BlogStore**.
EOF

# Upload and publish
cargo run --bin blogstore-cli -- upload hello.md --publish

# Visit http://localhost:8080 to see it live
```

---

## Page Routes

After starting the server, the following pages are available to readers.

> When deployed with `base_url` (e.g., `/blog-store`), all routes are nested under that prefix: `http://<host>/blog-store/`, etc.

| Page | URL | Description |
|---|---|---|
| Home | `/` | Paginated list of published posts |
| Post | `/posts/{slug}` | Individual post with full content |
| Tags | `/tags/{tag_slug}` | Posts filtered by tag |
| Archive | `/archive` | All posts grouped by year/month |
| Feed | `/atom.xml` | Atom 1.0 feed of the 20 most recent published posts (`/feed.xml` serves the same document) |
| Sitemap | `/sitemap.xml` | XML sitemap of all public pages (home, archive, published posts, tags) |

> **Set `[site] public_url` in production.** The feed and sitemap build every link from `public_url` + `base_url` + path. Without it, `/atom.xml` still parses and subscriptions still succeed, but post links are path-only — most feed readers cannot open them — and `/sitemap.xml` violates the sitemap protocol, which requires absolute URLs. The server logs a warning at startup when `public_url` is unset.

### Static Site Routes

Public routes for hosted static sites. These are served at the top level, nested under `base_url` like page routes; they are **not** under `/api`.

| Route | URL | Description |
|---|---|---|
| Static site entry | `/{static_sites_prefix}/{site_id}` | Serves the selected entry HTML file |
| Static site files | `/{static_sites_prefix}/{site_id}[/{*path}]` | Serves any file within the hosted site |

The `{static_sites_prefix}` is configured via `[static_sites] prefix` (default `__static__files`). Upload and delete endpoints are in the [API Reference](#static-sites).

### API Endpoints

The `/api` prefix is fixed (hardcoded in the server). If `base_url` is configured (e.g. `/blog`), all routes — including the API — are nested under it, so the API is served at `{base_url}/api/...` (e.g. `POST /blog/api/posts`). The paths below are relative to the `/api` prefix. Static assets are not part of the API.

Public (no auth required):

| Endpoint | Description |
|---|---|
| `GET /files/{file_id}` | Download an uploaded file (images, etc.) |
| `GET /posts` | List posts (JSON, paginated) — published posts only, when `public_list = true` |

Protected (requires `Authorization: Bearer <api_key>`):

| Endpoint | Description |
|---|---|
| `POST /posts` | Create a new post |
| `GET /posts` | List posts (JSON, paginated) — when `public_list = false` (default) |
| `GET /posts/{slug}` | Get post details (JSON) |
| `PUT /posts/{slug}` | Update a post |
| `DELETE /posts/{slug}` | Delete a post |
| `PATCH /posts/{slug}/publish` | Publish/unpublish a post |
| `POST /files` | Upload a file (base64) |
| `DELETE /files/{file_id}` | Delete an uploaded file |
| `POST /static-sites` | Upload a static site as a zip archive |
| `DELETE /static-sites/{site_id}` | Delete a static site and all its assets |

Static assets (CSS) are served at `GET /static/{*path}` — outside the `/api` prefix.

Full request/response examples in [API Reference](#api-reference) below.

---

## Configuration

BlogStore is configured via a `blogstore.toml` file and/or environment variables. Environment variables take precedence over the config file.

### Config File

All settings with their defaults:

```toml
[server]
host = "0.0.0.0"
port = 8080
# Subpath deployment: set to "/blog" when behind nginx at /blog/
base_url = ""

[database]
# Path to SQLite database file (relative to working dir or absolute)
path = "data/blogstore.db"

[site]
name = "My Blog"
description = "A blog about..."
# Required in production for usable feeds/sitemaps: the public origin
# (scheme + host, e.g. "https://example.com"). No path, no trailing slash.
# Every link in /atom.xml and /sitemap.xml is built from this value.
# When unset, links are path-only (feed readers can't open posts, search
# engines reject the sitemap) and a warning is logged at startup.
public_url = ""

[minio]
endpoint = "http://localhost:9000"
bucket = "blog-files"
access_key = "minioadmin"
secret_key = "minioadmin"
region = "us-east-1"

[auth]
# REQUIRED for write operations. Generate a strong random key.
api_key = "change-me-to-a-secret-key"
# Allow unauthenticated GET /api/posts (always returns published posts only)
public_list = false

[cache]
# Number of HTML pages to cache in memory
max_capacity = 200
# Cache TTL in seconds (1 hour default)
ttl_seconds = 3600

[static_sites]
# Object key prefix for stored static sites (single segment, no "/")
prefix = "__static__files"
# Default lifetime for a static site in days (float, at least 1 minute (1/1440 day)
# and at most 365 days; fractional days like 0.5 = 12 hours are supported and
# rounded to whole seconds; expires_at is fixed at upload time)
default_retention_days = 7
# Maximum total unpacked size of a static site in MB
max_total_size_mb = 200
# Maximum number of files in a single static site archive
max_files = 1000
```

### Environment Variables

Every config field can be set via environment variables with the pattern `BLOGSTORE__SECTION__KEY` (double underscore between section and key):

| Variable | Overrides |
|----------|-----------|
| `BLOGSTORE__SERVER__HOST` | `server.host` |
| `BLOGSTORE__SERVER__PORT` | `server.port` |
| `BLOGSTORE__SERVER__BASE_URL` | `server.base_url` |
| `BLOGSTORE__DATABASE__PATH` | `database.path` |
| `BLOGSTORE__SITE__NAME` | `site.name` |
| `BLOGSTORE__SITE__DESCRIPTION` | `site.description` |
| `BLOGSTORE__SITE__PUBLIC_URL` | `site.public_url` |
| `BLOGSTORE__MINIO__ENDPOINT` | `minio.endpoint` |
| `BLOGSTORE__MINIO__BUCKET` | `minio.bucket` |
| `BLOGSTORE__MINIO__ACCESS_KEY` | `minio.access_key` |
| `BLOGSTORE__MINIO__SECRET_KEY` | `minio.secret_key` |
| `BLOGSTORE__MINIO__REGION` | `minio.region` |
| `BLOGSTORE__AUTH__API_KEY` | `auth.api_key` |
| `BLOGSTORE__AUTH__PUBLIC_LIST` | `auth.public_list` |
| `BLOGSTORE__CACHE__MAX_CAPACITY` | `cache.max_capacity` |
| `BLOGSTORE__CACHE__TTL_SECONDS` | `cache.ttl_seconds` |
| `BLOGSTORE__STATIC_SITES__PREFIX` | `static_sites.prefix` |
| `BLOGSTORE__STATIC_SITES__DEFAULT_RETENTION_DAYS` | `static_sites.default_retention_days` (float days between 1 minute (1/1440 day) and 365 days; fractional values like `0.5` = 12 hours allowed) |
| `BLOGSTORE__STATIC_SITES__MAX_TOTAL_SIZE_MB` | `static_sites.max_total_size_mb` |
| `BLOGSTORE__STATIC_SITES__MAX_FILES` | `static_sites.max_files` |

Example:

```bash
export BLOGSTORE__AUTH__API_KEY="sk-my-secret"
export BLOGSTORE__SITE__NAME="My Tech Blog"
export BLOGSTORE__MINIO__ENDPOINT="http://minio:9000"
blogstore-server
```

### CLI Configuration

The CLI loads config from these sources (highest priority first):

1. `blogstore.toml` in the current directory
2. `~/.config/blogstore/config.toml`
3. Default: `http://localhost:8080` with empty key

```bash
# Store API key globally (once)
mkdir -p ~/.config/blogstore
cat > ~/.config/blogstore/config.toml << 'EOF'
[server]
api_url = "https://your-blog.example.com"
api_key = "sk-your-secret-key"
EOF
```

---

## Deployment

### Production Binary

```bash
# Build release
cargo build --release

# Create data directory
mkdir -p data

# Configure and run
cp blogstore.example.toml blogstore.toml
# Edit blogstore.toml with your settings, then:
./target/release/blogstore-server
```

You need MinIO or an S3-compatible service running separately in production.

If readers should be able to use the Atom feed or search engines to index the site, set `[site] public_url` to the blog's public origin (e.g. `https://example.com`) — feed readers and search engines need absolute URLs (see [Configuration](#configuration)).

### Nginx Reverse Proxy (Subpath)

If deploying behind nginx at a subpath (e.g., `https://example.com/blog/`):

```toml
[server]
base_url = "/blog"
```

Nginx configuration:

```nginx
location /blog/ {
    client_max_body_size 50m;
    proxy_pass http://127.0.0.1:8080/;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
}
```

### micro_proxy (Remote VPS)

Deploy to any VPS with a single sync + build step. See [Remote Deployment Guide](docs/local-development.md#remote-deployment-via-micro_proxy) for full details.

```bash
# 1. Sync source to remote
./scripts/remote-deploy.sh

# 2. SSH to remote, build & start
ssh user@your-vps
micro_proxy start
```

`micro_proxy start` automatically:
1. Runs `crates/server/setup.sh` to prepare a self-contained workspace
2. Builds via `crates/server/Dockerfile` (multi-stage Rust 1.93)
3. Starts the container with MinIO dependency

The server will be available at `http://<your-vps>/blog-store/`.

## CLI Usage

### `blogstore-cli upload`

Upload an Obsidian markdown file:

```bash
# Upload as draft (default)
blogstore-cli upload my-post.md

# Upload and publish immediately
blogstore-cli upload my-post.md --publish

# Update an existing post (matched by slug in frontmatter)
blogstore-cli upload my-post.md --update

# Specify assets directory for images
blogstore-cli upload my-post.md --assets-dir ./images
```

The upload command handles:
- Parsing YAML frontmatter (title, slug, aliases, tags, date, draft)
- Scanning Markdown for `![](image.png)` references
- Uploading images to server → MinIO
- Replacing image paths with `/api/files/{id}` URLs
- Creating or updating the post

### `blogstore-cli upload-site`

Upload a folder or zip archive as a static website:

```bash
# Upload a folder (zipped locally before sending)
blogstore-cli upload-site ./my-site

# Upload an already-built zip
blogstore-cli upload-site ./my-site.zip

# Specify a custom entry file when multiple HTML files exist
blogstore-cli upload-site ./my-site --entry about.html

# Override the default retention period (between 1 minute and 365 days;
# fractional days supported, e.g. 0.5 = 12 hours)
blogstore-cli upload-site ./my-site --retention-days 30
blogstore-cli upload-site ./my-site --retention-days 0.5
```

The command prints the absolute public URL of the hosted site.

### `blogstore-cli publish` / `unpublish`

```bash
# Publish a draft
blogstore-cli publish my-post-slug

# Unpublish (revert to draft)
blogstore-cli unpublish my-post-slug
```

### `blogstore-cli list`

```bash
# List published posts
blogstore-cli list

# List draft posts
blogstore-cli list --status draft
```

### `blogstore-cli show`

```bash
# Show post metadata
blogstore-cli show my-post-slug

# Show full raw Markdown content
blogstore-cli show my-post-slug --content
```

### `blogstore-cli delete`

```bash
blogstore-cli delete my-post-slug
```

### `blogstore-cli init`

Generate a default `blogstore.toml` in the current directory:

```bash
blogstore-cli init
```

### `blogstore-cli config`

Show current connection configuration (API key is masked):

```bash
blogstore-cli config
# Output:
# Server URL: http://localhost:8080
# Server API Key: sk-m***
```

---

## API Reference

All API endpoints return JSON. Protected endpoints require `Authorization: Bearer <api_key>` header.

All endpoints are under the fixed `/api` prefix; the headings below show paths relative to it (e.g. `POST /posts` → `POST /api/posts`). When `base_url` is set, the API is additionally nested under it (e.g. with `base_url = "/blog"`: `POST /blog/api/posts`).

### Posts

#### `POST /posts` — Create post

```json
{
  "title": "My Post",
  "slug": "my-post",
  "content": "Markdown content here...",
  "excerpt": "Optional excerpt",
  "tags": ["rust", "web"],
  "draft": false,
  "file_ids": ["uuid-of-uploaded-file"]
}
```

Response `201 Created`:
```json
{
  "slug": "my-post",
  "title": "My Post",
  "status": "published"
}
```

#### `GET /posts` — List posts

Query params: `?status=published&page=1&per_page=20`

Response `200 OK`:
```json
{
  "items": [
    {
      "slug": "my-post",
      "title": "My Post",
      "excerpt": "First 150 chars...",
      "tags": ["rust"],
      "created_at": "2026-06-30T00:00:00+00:00"
    }
  ],
  "page": 1,
  "per_page": 20,
  "total": 1
}
```

#### `GET /posts/{slug}` — Get post

Response `200 OK`:
```json
{
  "slug": "my-post",
  "title": "My Post",
  "content": "<h1>HTML rendered</h1>",
  "raw_content": "# Markdown source",
  "excerpt": "First 150 chars...",
  "status": "published",
  "tags": ["rust"],
  "created_at": "2026-06-30T00:00:00+00:00",
  "updated_at": "2026-06-30T00:00:00+00:00",
  "views": 0
}
```

`views` is the current view count and is **read-only** here: the public HTML post page increments it by 1 on every page view, while this JSON endpoint only returns the current value without counting.

#### `PUT /posts/{slug}` — Update post

```json
{
  "title": "Updated Title",
  "content": "New markdown content",
  "excerpt": "New excerpt",
  "tags": ["rust", "updated"]
}
```

#### `DELETE /posts/{slug}` — Delete post

Response: `{"deleted": true}`

#### `PATCH /posts/{slug}/publish` — Toggle publish

```json
{ "publish": true }
```

Response: `{"slug": "my-post", "status": "published"}`

### Files

#### `POST /files` — Upload file

```json
{
  "filename": "image.png",
  "data": "<base64-encoded file data>",
  "mimetype": "image/png"
}
```

Response `201 Created`:
```json
{
  "id": "uuid",
  "filename": "image.png",
  "size": 12345,
  "url": "/api/files/uuid"
}
```

#### `DELETE /files/{file_id}` — Delete file

Response: `{"deleted": true}`

### Static Sites

Protected upload/delete endpoints are under the fixed `/api` prefix. When `base_url` is set, all paths are additionally nested under it. The public serve routes are documented under [Static Site Routes](#static-site-routes).

#### `POST /static-sites` — Upload static site

`multipart/form-data` fields:

| Field | Required | Description |
|-------|----------|-------------|
| `file` | yes | Zip archive containing the static site |
| `entry` | no | Root-level HTML filename to use as entry point |
| `retention_days` | no | Lifetime in days as a float, between 1 minute (1/1440 day) and 365 days (fractional values like `0.5` = 12 hours are supported and internally rounded to whole seconds); `expires_at` is fixed at upload time; defaults to `static_sites.default_retention_days` |

Response `200 OK`:

```json
{
  "id": "uuid",
  "url": "/__static__files/uuid/index.html",
  "entry": "index.html",
  "expires_at": "2026-09-04T00:00:00+00:00"
}
```

The `url` field is a path; the CLI joins it with the configured server origin to produce the absolute URL. When `base_url` is configured the path includes that prefix (e.g. `/blog-store/__static__files/uuid/index.html`).

#### `DELETE /static-sites/{site_id}` — Delete static site

Protected. Deletes the metadata record and all associated MinIO objects.

Response: `204 No Content` with an empty body.

### Errors

All errors follow this format:

```json
{
  "error": "not_found",
  "message": "Post not found"
}
```

Common error codes: `not_found`, `conflict`, `validation_error`, `internal_error`, `unauthorized`, `storage_error`.

---

## Frontmatter Reference

Obsidian-style YAML frontmatter is parsed from Markdown files between `---` delimiters:

```yaml
---
title: My Post Title
slug: custom-slug
aliases:
  - alternate-slug
tags:
  - rust
  - web
date: 2026-06-30
excerpt: Custom excerpt (auto-generated if omitted)
draft: true
---
```

| Field | Purpose |
|-------|---------|
| `title` | Post title (required) |
| `slug` | URL slug (auto-generated from title if omitted) |
| `aliases` | First alias used as slug fallback |
| `tags` | List of tags |
| `date` | Currently ignored: not persisted or displayed; posts are ordered by upload time (`created_at`) |
| `excerpt` | Custom excerpt (auto-generated from content if omitted) |
| `draft` | `true` to save as draft (default: `false`) |

**Slug priority:** `explicit slug > frontmatter.slug > frontmatter.aliases[0] > slugify(title) > "untitled"`

---

## Development

```bash
# Check compilation (fast)
cargo check

# Build everything
cargo build

# Start local environment (MinIO + Server)
./scripts/local-dev.sh

# Or start only MinIO (if server is already running)
./scripts/local-dev.sh --minio

# Run CLI commands
cargo run --bin blogstore-cli -- upload my-post.md
```

### Adding Templates

Templates are embedded at compile time via `rust-embed`. Add `.html` files to `crates/server/templates/` and they're automatically available. Templates use the [minijinja](https://docs.rs/minijinja/latest/minijinja/) syntax (Jinja2-compatible).

### Modifying the Database Schema

Schema changes are additive: add new `CREATE TABLE IF NOT EXISTS` statements in `crates/core/src/db.rs`. For column additions to an existing table, probe for the column in `init_db()` (`crates/core/src/db.rs`) via `pragma_table_info`, and run `ALTER TABLE posts ADD COLUMN ...` only when the column is missing — this runs automatically at startup and is idempotent (SQLite's `ADD COLUMN` does not support `IF NOT EXISTS`). Destructive changes still require a manual migration step and must be documented.

---

## License

MIT
