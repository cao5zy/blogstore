# ADR-0003: Database Design

**Status:** Accepted  
**Date:** 2026-06-30  
**Tags:** database, sqlite, sqlx

## Context

BlogStore needs persistent storage for posts, tags, files, and API keys. The project requires simplicity (no external database server), portability, and zero manual schema management.

## Decision

### Database Engine: SQLite via sqlx

- [SQLite](https://www.sqlite.org/) — embedded, zero-configuration, file-based.
- [sqlx](https://github.com/launchbadge/sqlx) (v0.8) — async Rust SQL toolkit with compile-time checked queries.
- Runtime: `runtime-tokio` + `sqlite` features.
- No ORM — raw SQL queries for full control and transparency.

### Connection Pool

- `SqlitePool` with `max_connections: 5` (SQLite is single-writer, so a small pool is appropriate).
- WAL mode enabled (`PRAGMA journal_mode=WAL`) for better concurrent read performance.
- Foreign keys enabled (`PRAGMA foreign_keys=ON`).

### Schema: 6 Tables + Indexes

```
posts
├── id          TEXT PRIMARY KEY (UUID v4)
├── slug        TEXT NOT NULL UNIQUE
├── title       TEXT NOT NULL
├── content     TEXT NOT NULL (raw Markdown)
├── excerpt     TEXT NOT NULL DEFAULT ''
├── status      TEXT NOT NULL DEFAULT 'draft' CHECK(status IN ('draft','published'))
├── created_at  TEXT NOT NULL (ISO 8601)
├── updated_at  TEXT NOT NULL (ISO 8601)
└── views       INTEGER NOT NULL DEFAULT 0 (view count, incremented per page view)

tags
├── id          TEXT PRIMARY KEY (UUID v4)
├── name        TEXT NOT NULL UNIQUE
└── slug        TEXT NOT NULL UNIQUE

post_tags
├── post_id     TEXT NOT NULL REFERENCES posts(id) ON DELETE CASCADE
├── tag_id      TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE
└── PRIMARY KEY (post_id, tag_id)

files
├── id          TEXT PRIMARY KEY (UUID v4)
├── filename    TEXT NOT NULL
├── mimetype    TEXT NOT NULL
├── size        INTEGER NOT NULL
├── object_key  TEXT NOT NULL UNIQUE (MinIO/S3 key)
└── created_at  TEXT NOT NULL (ISO 8601)

post_files
├── post_id     TEXT NOT NULL REFERENCES posts(id) ON DELETE CASCADE
├── file_id     TEXT NOT NULL REFERENCES files(id) ON DELETE CASCADE
└── PRIMARY KEY (post_id, file_id)

api_keys
├── id          TEXT PRIMARY KEY (UUID v4)
├── key_hash    TEXT NOT NULL UNIQUE (SHA-256 hex)
├── name        TEXT NOT NULL
├── enabled     INTEGER NOT NULL DEFAULT 1
└── created_at  TEXT NOT NULL (ISO 8601)
```

### Indexes

- `idx_posts_slug` on `posts(slug)`
- `idx_posts_status` on `posts(status)`
- `idx_posts_created` on `posts(created_at)`
- `idx_tags_slug` on `tags(slug)`
- `idx_files_object_key` on `files(object_key)`

### Auto-Migration

- All `CREATE TABLE IF NOT EXISTS` and `CREATE INDEX IF NOT EXISTS` statements run on startup.
- No migration framework — schema changes are additive only in future versions.
- No `user_version` / versioned migration table: a single change is self-describing via its idempotent probe. If migrations accumulate in the future, versioned migrations would be introduced at that point.
- Adding a column to an existing table follows the idempotent pattern in `init_db()`: probe the table with `SELECT name FROM pragma_table_info('posts')` and run `ALTER TABLE posts ADD COLUMN ...` only when the column is missing. `CREATE TABLE IF NOT EXISTS` cannot add columns to an existing table, and SQLite's `ADD COLUMN` does not support `IF NOT EXISTS` — hence the probe guard.
- For destructive changes, a manual migration step would be documented.

### Slug Generation Priority

When creating a post, the slug is determined by the first available value in this order:

1. `slug` field from API payload (explicit slug)
2. `slug` field from frontmatter (Obsidian YAML)
3. `aliases[0]` from frontmatter (Obsidian aliases)
4. Auto-generated via `slugify(title)` — lowercase, hyphens for spaces, remove special chars

## Consequences

- Pro: Zero database setup — just provide a file path.
- Pro: Easy backups — single SQLite file.
- Pro: WAL mode allows concurrent reads during writes.
- Pro: CASCADE deletes maintain referential integrity.
- Con: Not suitable for multi-writer high-concurrency scenarios.
- Con: Schema changes need careful handling (no automatic migrations).
- Con: SQLite's TEXT type stores ISO 8601 strings (no native datetime type, but portable).
