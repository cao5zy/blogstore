# BlogStore

A self-hosted blog engine built with Rust. Write posts in Obsidian (or any Markdown editor), upload via CLI, and serve fast SSR HTML pages.

**Tech Stack:** Rust · Axum · SQLite · MinIO · minijinja · comrak

---

## Features

- **Obsidian-first workflow** — upload `.md` files with YAML frontmatter, images handled automatically
- **SSR HTML** — server-side rendered pages with no JavaScript framework
- **Dark mode** — responsive theme with `prefers-color-scheme` support
- **Markdown with GFM** — tables, task lists, footnotes, strikethrough, autolink
- **Draft/published workflow** — write in private, publish when ready
- **SEO** — Open Graph tags, JSON-LD structured data, clean URLs
- **Image hosting** — files stored in MinIO/S3, served through the app
- **CLI tool** — full content management from the terminal
- **Pagination** — configurable post listing with page navigation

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

### API Endpoints

Public (no auth required):

| Endpoint | Description |
|---|---|
| `GET /api/files/{file_id}` | Download an uploaded file (images, etc.) |
| `GET /static/{*path}` | Static assets (CSS) |

Protected (requires `Authorization: Bearer <api_key>`):

| Endpoint | Description |
|---|---|
| `POST /api/posts` | Create a new post |
| `GET /api/posts` | List posts (JSON, paginated) |
| `GET /api/posts/{slug}` | Get post details (JSON) |
| `PUT /api/posts/{slug}` | Update a post |
| `DELETE /api/posts/{slug}` | Delete a post |
| `PATCH /api/posts/{slug}/publish` | Publish/unpublish a post |
| `POST /api/files` | Upload a file (base64) |
| `DELETE /api/files/{file_id}` | Delete an uploaded file |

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

[minio]
endpoint = "http://localhost:9000"
bucket = "blog-files"
access_key = "minioadmin"
secret_key = "minioadmin"
region = "us-east-1"

[auth]
# REQUIRED for write operations. Generate a strong random key.
api_key = "change-me-to-a-secret-key"

[cache]
# Number of HTML pages to cache in memory
max_capacity = 200
# Cache TTL in seconds (1 hour default)
ttl_seconds = 3600
```

### Environment Variables

Every config field can be set via environment variables with the pattern `BLOGSTORE_SECTION_KEY`:

| Variable | Overrides |
|----------|-----------|
| `BLOGSTORE_SERVER_HOST` | `server.host` |
| `BLOGSTORE_SERVER_PORT` | `server.port` |
| `BLOGSTORE_SERVER_BASE_URL` | `server.base_url` |
| `BLOGSTORE_DATABASE_PATH` | `database.path` |
| `BLOGSTORE_SITE_NAME` | `site.name` |
| `BLOGSTORE_SITE_DESCRIPTION` | `site.description` |
| `BLOGSTORE_MINIO_ENDPOINT` | `minio.endpoint` |
| `BLOGSTORE_MINIO_BUCKET` | `minio.bucket` |
| `BLOGSTORE_MINIO_ACCESS_KEY` | `minio.access_key` |
| `BLOGSTORE_MINIO_SECRET_KEY` | `minio.secret_key` |
| `BLOGSTORE_MINIO_REGION` | `minio.region` |
| `BLOGSTORE_AUTH_API_KEY` | `auth.api_key` |
| `BLOGSTORE_CACHE_MAX_CAPACITY` | `cache.max_capacity` |
| `BLOGSTORE_CACHE_TTL_SECONDS` | `cache.ttl_seconds` |

Example:

```bash
export BLOGSTORE_AUTH_API_KEY="sk-my-secret"
export BLOGSTORE_SITE_NAME="My Tech Blog"
export BLOGSTORE_MINIO_ENDPOINT="http://minio:9000"
blogstore-server
```

### CLI Configuration

The CLI loads config from these sources (highest priority first):

1. `BLOGSTORE_CLI_SERVER_API_URL` and `BLOGSTORE_CLI_SERVER_API_KEY` env vars
2. `BLOGSTORE_SERVER_API_URL` and `BLOGSTORE_AUTH_API_KEY` env vars
3. `blogstore.toml` in the current directory
4. `~/.config/blogstore/config.toml`
5. Default: `http://localhost:8080` with empty key

```bash
# Store API key globally (once)
mkdir -p ~/.config/blogstore
cat > ~/.config/blogstore/config.toml << 'EOF'
[server]
api_url = "https://your-blog.example.com"
api_key = "sk-your-secret-key"
EOF
```

Or use environment variables per session:

```bash
export BLOGSTORE_AUTH_API_KEY="sk-your-secret-key"
blogstore-cli list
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

### Nginx Reverse Proxy (Subpath)

If deploying behind nginx at a subpath (e.g., `https://example.com/blog/`):

```toml
[server]
base_url = "/blog"
```

Nginx configuration:

```nginx
location /blog/ {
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

### Posts

#### `POST /api/posts` — Create post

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

#### `GET /api/posts` — List posts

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

#### `GET /api/posts/{slug}` — Get post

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
  "updated_at": "2026-06-30T00:00:00+00:00"
}
```

#### `PUT /api/posts/{slug}` — Update post

```json
{
  "title": "Updated Title",
  "content": "New markdown content",
  "excerpt": "New excerpt",
  "tags": ["rust", "updated"]
}
```

#### `DELETE /api/posts/{slug}` — Delete post

Response: `{"deleted": true}`

#### `PATCH /api/posts/{slug}/publish` — Toggle publish

```json
{ "publish": true }
```

Response: `{"slug": "my-post", "status": "published"}`

### Files

#### `POST /api/files` — Upload file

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

#### `DELETE /api/files/{file_id}` — Delete file

Response: `{"deleted": true}`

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
| `date` | Publish date (display only, not used for ordering) |
| `excerpt` | Custom excerpt (auto-generated from content if omitted) |
| `draft` | `true` to save as draft (default: `false`) |

**Slug priority:** `explicit slug > frontmatter.slug > frontmatter.aliases[0] > slugify(title) > "untitled"`

---

## Project Structure

```
blogstore/
├── Cargo.toml                    # Workspace root
├── scripts/
│   └── local-dev.sh              # Local dev environment (MinIO + Server)
├── blogstore.example.toml        # Example config
├── crates/
│   ├── core/                     # blogstore-core library
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs            # Module declarations
│   │       ├── models.rs         # Domain + API types
│   │       ├── db.rs             # SQLite operations
│   │       ├── storage.rs        # StorageBackend trait + MinIO
│   │       └── rendering.rs      # Markdown, templates, frontmatter
│   ├── server/                   # blogstore-server binary
│   │   ├── Cargo.toml
│   │   ├── templates/            # minijinja HTML templates
│   │   │   ├── base.html
│   │   │   ├── index.html
│   │   │   ├── post.html
│   │   │   ├── tag.html
│   │   │   └── archive.html
│   │   ├── static/
│   │   │   └── style.css         # Default theme CSS
│   │   └── src/
│   │       ├── main.rs           # Server entrypoint
│   │       ├── config.rs         # Config structs + loading
│   │       ├── auth.rs           # API key middleware
│   │       ├── state.rs          # AppState
│   │       ├── static_files.rs   # Embedded CSS serving
│   │       └── handlers/
│   │           ├── mod.rs
│   │           ├── pages.rs      # Public HTML handlers
│   │           └── posts.rs      # Protected API handlers
│   └── cli/                      # blogstore-cli binary
│       ├── Cargo.toml
│       └── src/
│           ├── main.rs           # CLI entrypoint + commands
│           ├── client.rs         # HTTP API client
│           └── config.rs         # CLI config loading
└── docs/
    └── adr/                      # Architecture Decision Records
        ├── ADR-0001-rendering-strategy-and-content-model.md
        ├── ADR-0002-project-structure-and-crate-organization.md
        ├── ADR-0003-database-design.md
        ├── ADR-0004-file-storage-backend-abstraction.md
        ├── ADR-0005-api-design-authentication-and-caching.md
        ├── ADR-0006-cli-tool-design.md
        └── ADR-0007-deployment-strategy.md
```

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

Schema changes are additive: add new `CREATE TABLE IF NOT EXISTS` statements in `crates/core/src/db.rs`. For column additions, use `ALTER TABLE` with `IF NOT EXISTS` checks (or manual migration steps for destructive changes).

---

## License

MIT
