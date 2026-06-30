# ADR-0002: Project Structure and Crate Organization

**Status:** Accepted  
**Date:** 2026-06-30  
**Tags:** architecture, workspace

## Context

The project has three distinct concerns: shared domain logic, a web server, and a CLI tool. These must be developed, tested, and deployed independently.

## Decision

### Rust Workspace with Three Crates

The project is a Cargo workspace with three members:

```
blogstore/
├── Cargo.toml          # workspace root
├── crates/
│   ├── core/           # blogstore-core — shared domain library
│   ├── server/         # blogstore-server — Axum HTTP server
│   └── cli/            # blogstore-cli — CLI tool
```

#### `blogstore-core`
- **Purpose:** Shared domain logic, no executable.
- **Contents:**
  - `models.rs` — Domain types (Post, Tag, FileRecord, ApiKey) + API request/response types.
  - `db.rs` — SQLite database operations (sqlx queries, auto-migration, CRUD).
  - `storage.rs` — StorageBackend trait + MinioBackend implementation.
  - `rendering.rs` — Markdown rendering (comrak), frontmatter parsing (serde_yaml), template engine (minijinja), slugify.
- **Dependencies:** serde, comrak, minijinja, sqlx, uuid, chrono, aws-sdk-s3, thiserror, async-trait, tracing.

#### `blogstore-server`
- **Purpose:** HTTP server binary. Depends on `blogstore-core`.
- **Contents:**
  - `main.rs` — Entry point: config loading, DB init, storage init, template loading, router setup.
  - `config.rs` — Config structs with TOML + env var sources.
  - `auth.rs` — API key authentication middleware.
  - `state.rs` — AppState (shared Arc state).
  - `handlers/pages.rs` — Public HTML page handlers.
  - `handlers/posts.rs` — Protected JSON API handlers.
  - `static_files.rs` — Embedded CSS file serving.
  - `templates/` — 5 minijinja templates (embedded at compile time).
  - `static/` — CSS file (embedded at compile time).
- **Dependencies:** axum, tokio, tower-http, moka, rust-embed, sha2, base64, config crate.

#### `blogstore-cli`
- **Purpose:** CLI binary for uploading and managing posts. Depends on `blogstore-core`.
- **Contents:**
  - `main.rs` — Clap CLI with all subcommands.
  - `client.rs` — Reqwest HTTP client wrapping all server API endpoints.
  - `config.rs` — CLI-specific config loading.
- **Dependencies:** clap, reqwest, tokio, regex, base64, config crate, dirs.

## Consequences

- Pro: Server can be deployed without CLI dependencies (smaller Docker image).
- Pro: CLI can be distributed separately for content authors.
- Pro: Core library is reusable (e.g., third-party tools could use the models).
- Pro: Clear dependency direction: cli → core ← server, no circular deps.
- Con: Three crates means more Cargo.toml management and version bumps.
- Con: Shared types (models) in core mean both server and CLI depend on the same version.
