use sqlx::SqlitePool;
use tracing::info;

use crate::models::*;

// ── Initialization ─────────────────────────────────────────────

pub async fn init_db(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS posts (
            id         TEXT PRIMARY KEY,
            slug       TEXT NOT NULL UNIQUE,
            title      TEXT NOT NULL,
            content    TEXT NOT NULL,
            excerpt    TEXT NOT NULL DEFAULT '',
            status     TEXT NOT NULL DEFAULT 'draft' CHECK(status IN ('draft','published')),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            views      INTEGER NOT NULL DEFAULT 0
        );
        "#,
    )
    .execute(pool)
    .await?;

    // Idempotent probe migration: SQLite's ALTER TABLE ADD COLUMN has no
    // IF NOT EXISTS, so probe existing columns and only ALTER when missing.
    let columns: Vec<String> =
        sqlx::query_scalar::<_, String>("SELECT name FROM pragma_table_info('posts')")
            .fetch_all(pool)
            .await?;
    if !columns.iter().any(|c| c == "views") {
        sqlx::query("ALTER TABLE posts ADD COLUMN views INTEGER NOT NULL DEFAULT 0")
            .execute(pool)
            .await?;
    }

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS tags (
            id   TEXT PRIMARY KEY,
            name TEXT NOT NULL UNIQUE,
            slug TEXT NOT NULL UNIQUE
        );
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS post_tags (
            post_id TEXT NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
            tag_id  TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
            PRIMARY KEY (post_id, tag_id)
        );
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS files (
            id         TEXT PRIMARY KEY,
            filename   TEXT NOT NULL,
            mimetype   TEXT NOT NULL,
            size       INTEGER NOT NULL,
            object_key TEXT NOT NULL UNIQUE,
            created_at TEXT NOT NULL
        );
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS post_files (
            post_id TEXT NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
            file_id TEXT NOT NULL REFERENCES files(id) ON DELETE CASCADE,
            PRIMARY KEY (post_id, file_id)
        );
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS api_keys (
            id        TEXT PRIMARY KEY,
            key_hash  TEXT NOT NULL UNIQUE,
            name      TEXT NOT NULL,
            enabled   INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS static_sites (
            id         TEXT PRIMARY KEY,
            entry      TEXT NOT NULL,
            created_at TEXT NOT NULL,
            expires_at TEXT NOT NULL
        );
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS static_site_files (
            site_id       TEXT NOT NULL REFERENCES static_sites(id) ON DELETE CASCADE,
            relative_path TEXT NOT NULL,
            object_key    TEXT NOT NULL,
            size          INTEGER NOT NULL,
            mimetype      TEXT NOT NULL,
            PRIMARY KEY (site_id, relative_path)
        );
        "#,
    )
    .execute(pool)
    .await?;

    // Indexes
    for idx in &[
        "CREATE INDEX IF NOT EXISTS idx_posts_slug ON posts(slug)",
        "CREATE INDEX IF NOT EXISTS idx_posts_status ON posts(status)",
        "CREATE INDEX IF NOT EXISTS idx_posts_created ON posts(created_at)",
        "CREATE INDEX IF NOT EXISTS idx_tags_slug ON tags(slug)",
        "CREATE INDEX IF NOT EXISTS idx_files_object_key ON files(object_key)",
        "CREATE INDEX IF NOT EXISTS idx_static_site_files_object_key ON static_site_files(object_key)",
    ] {
        sqlx::query(idx).execute(pool).await?;
    }

    info!("Database initialized successfully");
    Ok(())
}

// ── Posts ──────────────────────────────────────────────────────

/// A lightweight row for feed generation. Tags are fetched separately so the
/// shape stays narrow and independent of the JSON API `PostSummary`.
#[derive(Debug, Clone)]
pub struct FeedEntry {
    pub slug: String,
    pub title: String,
    pub excerpt: String,
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

pub async fn list_posts(
    pool: &SqlitePool,
    status: &str,
    page: i64,
    per_page: i64,
) -> Result<PaginatedResponse<PostSummary>, sqlx::Error> {
    let offset = (page - 1) * per_page;

    let total: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM posts WHERE status = ?1")
        .bind(status)
        .fetch_one(pool)
        .await?;

    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT slug, title, excerpt, created_at FROM posts WHERE status = ?1 ORDER BY created_at DESC LIMIT ?2 OFFSET ?3",
    )
    .bind(status)
    .bind(per_page)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let mut items = Vec::with_capacity(rows.len());
    for (slug, title, excerpt, created_at) in &rows {
        let tags = get_post_tags_by_slug(pool, slug).await?;
        items.push(PostSummary {
            slug: slug.clone(),
            title: title.clone(),
            excerpt: excerpt.clone(),
            tags,
            created_at: created_at.clone(),
        });
    }

    Ok(PaginatedResponse {
        items,
        page,
        per_page,
        total: total.0,
    })
}

/// The 20 most recent published posts, ordered by `created_at DESC`.
/// Returns a narrow struct suitable for Atom feed generation.
pub async fn recent_published_posts_for_feed(
    pool: &SqlitePool,
    limit: i64,
) -> Result<Vec<FeedEntry>, sqlx::Error> {
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT slug, title, excerpt, created_at, updated_at FROM posts WHERE status = 'published' ORDER BY created_at DESC LIMIT ?1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;

    let mut items = Vec::with_capacity(rows.len());
    for (slug, title, excerpt, created_at, updated_at) in &rows {
        let tags = get_post_tags_by_slug(pool, slug).await?;
        items.push(FeedEntry {
            slug: slug.clone(),
            title: title.clone(),
            excerpt: excerpt.clone(),
            tags,
            created_at: created_at.clone(),
            updated_at: updated_at.clone(),
        });
    }

    Ok(items)
}

/// All published posts with their `updated_at`, for sitemap generation.
pub async fn published_posts_for_sitemap(
    pool: &SqlitePool,
) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT slug, updated_at FROM posts WHERE status = 'published' ORDER BY created_at DESC",
    )
    .fetch_all(pool)
    .await
}

/// Maximum `updated_at` across all published posts.
/// Returns `None` when there are no published posts.
pub async fn max_updated_at_published(pool: &SqlitePool) -> Result<Option<String>, sqlx::Error> {
    let row: Option<(Option<String>,)> =
        sqlx::query_as("SELECT MAX(updated_at) FROM posts WHERE status = 'published'")
            .fetch_optional(pool)
            .await?;
    Ok(row.and_then(|r| r.0))
}

/// Tags that have at least one published post, with the latest `updated_at`
/// among the tag's published posts. Uses the stored `slug` as the canonical
/// tag identifier (same derivation used by tag pages).
pub async fn sitemap_tags(pool: &SqlitePool) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT t.slug, MAX(p.updated_at)
        FROM tags t
        JOIN post_tags pt ON pt.tag_id = t.id
        JOIN posts p ON p.id = pt.post_id
        WHERE p.status = 'published'
        GROUP BY t.slug
        ORDER BY t.slug
        "#,
    )
    .fetch_all(pool)
    .await
}

pub async fn get_post_by_slug(pool: &SqlitePool, slug: &str) -> Result<Option<Post>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, String, String, String, String, String, String, String)>(
        "SELECT id, slug, title, content, excerpt, status, created_at, updated_at FROM posts WHERE slug = ?1",
    )
    .bind(slug)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().next().map(
        |(id, slug, title, content, excerpt, status, created_at, updated_at)| Post {
            id,
            slug,
            title,
            content,
            excerpt,
            status,
            created_at,
            updated_at,
        },
    ))
}

/// Increment the view count of a published post by slug.
/// Returns `Some(new_view_count)` on success, or `None` if the post is a draft
/// or does not exist.
pub async fn increment_post_views(
    pool: &SqlitePool,
    slug: &str,
) -> Result<Option<i64>, sqlx::Error> {
    let row = sqlx::query_as::<_, (i64,)>(
        "UPDATE posts SET views = views + 1 WHERE slug = ?1 AND status = 'published' RETURNING views",
    )
    .bind(slug)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|(views,)| views))
}

/// Get the view count of a published post by slug.
/// Returns `Some(views)` on success, or `None` if the post is a draft or does not exist.
pub async fn get_post_views(pool: &SqlitePool, slug: &str) -> Result<Option<i64>, sqlx::Error> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT views FROM posts WHERE slug = ?1 AND status = 'published'",
    )
    .bind(slug)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|(views,)| views))
}

pub async fn get_post_tags_by_slug(
    pool: &SqlitePool,
    slug: &str,
) -> Result<Vec<String>, sqlx::Error> {
    let rows: Vec<(String,)> = sqlx::query_as(
        r#"
        SELECT t.name FROM tags t
        JOIN post_tags pt ON pt.tag_id = t.id
        JOIN posts p ON p.id = pt.post_id
        WHERE p.slug = ?1
        ORDER BY t.name
        "#,
    )
    .bind(slug)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(|r| r.0).collect())
}

pub async fn get_posts_by_tag(
    pool: &SqlitePool,
    tag_slug: &str,
    status: &str,
    page: i64,
    per_page: i64,
) -> Result<PaginatedResponse<PostSummary>, sqlx::Error> {
    let offset = (page - 1) * per_page;

    // First get the tag id
    let tag_id: Option<(String,)> = sqlx::query_as("SELECT id FROM tags WHERE slug = ?1")
        .bind(tag_slug)
        .fetch_optional(pool)
        .await?;

    let tag_id = match tag_id {
        Some((id,)) => id,
        None => {
            return Ok(PaginatedResponse {
                items: vec![],
                page,
                per_page,
                total: 0,
            });
        }
    };

    let total: (i64,) = sqlx::query_as(
        r#"
        SELECT COUNT(*) FROM post_tags pt
        JOIN posts p ON p.id = pt.post_id
        WHERE pt.tag_id = ?1 AND p.status = ?2
        "#,
    )
    .bind(&tag_id)
    .bind(status)
    .fetch_one(pool)
    .await?;

    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        r#"
        SELECT p.slug, p.title, p.excerpt, p.created_at
        FROM posts p
        JOIN post_tags pt ON pt.post_id = p.id
        WHERE pt.tag_id = ?1 AND p.status = ?2
        ORDER BY p.created_at DESC
        LIMIT ?3 OFFSET ?4
        "#,
    )
    .bind(&tag_id)
    .bind(status)
    .bind(per_page)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let mut items = Vec::with_capacity(rows.len());
    for (slug, title, excerpt, created_at) in &rows {
        let tags = get_post_tags_by_slug(pool, slug).await?;
        items.push(PostSummary {
            slug: slug.clone(),
            title: title.clone(),
            excerpt: excerpt.clone(),
            tags,
            created_at: created_at.clone(),
        });
    }

    Ok(PaginatedResponse {
        items,
        page,
        per_page,
        total: total.0,
    })
}

pub async fn create_post(pool: &SqlitePool, post: &Post) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO posts (id, slug, title, content, excerpt, status, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
        "#,
    )
    .bind(&post.id)
    .bind(&post.slug)
    .bind(&post.title)
    .bind(&post.content)
    .bind(&post.excerpt)
    .bind(&post.status)
    .bind(&post.created_at)
    .bind(&post.updated_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn update_post(pool: &SqlitePool, post: &Post) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE posts SET title = ?1, content = ?2, excerpt = ?3, updated_at = ?4, status = ?5
        WHERE slug = ?6
        "#,
    )
    .bind(&post.title)
    .bind(&post.content)
    .bind(&post.excerpt)
    .bind(&post.updated_at)
    .bind(&post.status)
    .bind(&post.slug)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_post(pool: &SqlitePool, slug: &str) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM posts WHERE slug = ?1")
        .bind(slug)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn set_post_status(
    pool: &SqlitePool,
    slug: &str,
    status: &str,
) -> Result<bool, sqlx::Error> {
    let now = chrono::Utc::now().to_rfc3339();
    let result = sqlx::query("UPDATE posts SET status = ?1, updated_at = ?2 WHERE slug = ?3")
        .bind(status)
        .bind(&now)
        .bind(slug)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn post_exists_by_slug(pool: &SqlitePool, slug: &str) -> Result<bool, sqlx::Error> {
    let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM posts WHERE slug = ?1")
        .bind(slug)
        .fetch_one(pool)
        .await?;
    Ok(row.0 > 0)
}

// ── Tags ───────────────────────────────────────────────────────

pub async fn create_or_get_tag(
    pool: &SqlitePool,
    name: &str,
    slug: &str,
) -> Result<Tag, sqlx::Error> {
    // Try to find existing
    let existing: Option<(String, String, String)> =
        sqlx::query_as("SELECT id, name, slug FROM tags WHERE slug = ?1")
            .bind(slug)
            .fetch_optional(pool)
            .await?;

    if let Some((id, name, slug)) = existing {
        return Ok(Tag { id, name, slug });
    }

    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO tags (id, name, slug) VALUES (?1, ?2, ?3)")
        .bind(&id)
        .bind(name)
        .bind(slug)
        .execute(pool)
        .await?;

    Ok(Tag {
        id,
        name: name.to_string(),
        slug: slug.to_string(),
    })
}

pub async fn set_post_tags(
    pool: &SqlitePool,
    post_id: &str,
    tag_names: &[String],
) -> Result<Vec<Tag>, sqlx::Error> {
    // Remove existing tags
    sqlx::query("DELETE FROM post_tags WHERE post_id = ?1")
        .bind(post_id)
        .execute(pool)
        .await?;

    let mut tags = Vec::new();
    for name in tag_names {
        let slug = slugify_tag(name);
        let tag = create_or_get_tag(pool, name, &slug).await?;
        sqlx::query("INSERT OR IGNORE INTO post_tags (post_id, tag_id) VALUES (?1, ?2)")
            .bind(post_id)
            .bind(&tag.id)
            .execute(pool)
            .await?;
        tags.push(tag);
    }
    Ok(tags)
}

fn slugify_tag(name: &str) -> String {
    name.to_lowercase()
        .replace(' ', "-")
        .replace(|c: char| !c.is_alphanumeric() && c != '-', "")
        .trim_matches('-')
        .to_string()
}

// ── Files ──────────────────────────────────────────────────────

pub async fn create_file(pool: &SqlitePool, file: &FileRecord) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO files (id, filename, mimetype, size, object_key, created_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        "#,
    )
    .bind(&file.id)
    .bind(&file.filename)
    .bind(&file.mimetype)
    .bind(file.size)
    .bind(&file.object_key)
    .bind(&file.created_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_file(pool: &SqlitePool, id: &str) -> Result<Option<FileRecord>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, String, String, i64, String, String)>(
        "SELECT id, filename, mimetype, size, object_key, created_at FROM files WHERE id = ?1",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .next()
        .map(
            |(id, filename, mimetype, size, object_key, created_at)| FileRecord {
                id,
                filename,
                mimetype,
                size,
                object_key,
                created_at,
            },
        ))
}

pub async fn delete_file_record(pool: &SqlitePool, id: &str) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM files WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn link_post_file(
    pool: &SqlitePool,
    post_id: &str,
    file_id: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT OR IGNORE INTO post_files (post_id, file_id) VALUES (?1, ?2)")
        .bind(post_id)
        .bind(file_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn clear_post_files(pool: &SqlitePool, post_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM post_files WHERE post_id = ?1")
        .bind(post_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_post_files(
    pool: &SqlitePool,
    post_id: &str,
) -> Result<Vec<FileRecord>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, String, String, i64, String, String)>(
        r#"
        SELECT f.id, f.filename, f.mimetype, f.size, f.object_key, f.created_at
        FROM files f
        JOIN post_files pf ON pf.file_id = f.id
        WHERE pf.post_id = ?1
        "#,
    )
    .bind(post_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, filename, mimetype, size, object_key, created_at)| FileRecord {
                id,
                filename,
                mimetype,
                size,
                object_key,
                created_at,
            },
        )
        .collect())
}

pub async fn get_orphan_files(pool: &SqlitePool) -> Result<Vec<FileRecord>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, String, String, i64, String, String)>(
        r#"
        SELECT f.id, f.filename, f.mimetype, f.size, f.object_key, f.created_at
        FROM files f
        LEFT JOIN post_files pf ON pf.file_id = f.id
        WHERE pf.post_id IS NULL
        "#,
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, filename, mimetype, size, object_key, created_at)| FileRecord {
                id,
                filename,
                mimetype,
                size,
                object_key,
                created_at,
            },
        )
        .collect())
}

// ── API Keys ───────────────────────────────────────────────────

pub async fn verify_api_key(pool: &SqlitePool, key_hash: &str) -> Result<bool, sqlx::Error> {
    let row: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM api_keys WHERE key_hash = ?1 AND enabled = 1")
            .bind(key_hash)
            .fetch_one(pool)
            .await?;
    Ok(row.0 > 0)
}

pub async fn seed_api_key(
    pool: &SqlitePool,
    key_hash: &str,
    name: &str,
) -> Result<(), sqlx::Error> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO api_keys (id, key_hash, name, enabled, created_at)
        VALUES (?1, ?2, ?3, 1, ?4)
        "#,
    )
    .bind(&id)
    .bind(key_hash)
    .bind(name)
    .bind(&now)
    .execute(pool)
    .await?;
    Ok(())
}

// ── Static Sites ───────────────────────────────────────────────

pub async fn create_static_site(
    pool: &SqlitePool,
    entry: &str,
    retention_days: f64,
) -> Result<StaticSite, sqlx::Error> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now();
    let created_at = now.to_rfc3339();
    let retention_secs = (retention_days * 86_400.0).round() as i64;
    let expires_at = chrono::Duration::try_seconds(retention_secs)
        .map(|d| (now + d).to_rfc3339())
        .ok_or_else(|| sqlx::Error::Protocol("retention_days overflows duration".to_string()))?;

    sqlx::query(
        r#"
        INSERT INTO static_sites (id, entry, created_at, expires_at)
        VALUES (?1, ?2, ?3, ?4)
        "#,
    )
    .bind(&id)
    .bind(entry)
    .bind(&created_at)
    .bind(&expires_at)
    .execute(pool)
    .await?;

    Ok(StaticSite {
        id,
        entry: entry.to_string(),
        created_at,
        expires_at,
    })
}

pub async fn create_static_site_file(
    pool: &SqlitePool,
    site_id: &str,
    relative_path: &str,
    object_key: &str,
    size: i64,
    mimetype: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO static_site_files (site_id, relative_path, object_key, size, mimetype)
        VALUES (?1, ?2, ?3, ?4, ?5)
        "#,
    )
    .bind(site_id)
    .bind(relative_path)
    .bind(object_key)
    .bind(size)
    .bind(mimetype)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_static_site(
    pool: &SqlitePool,
    id: &str,
) -> Result<Option<StaticSite>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, String, String, String)>(
        "SELECT id, entry, created_at, expires_at FROM static_sites WHERE id = ?1",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .next()
        .map(|(id, entry, created_at, expires_at)| StaticSite {
            id,
            entry,
            created_at,
            expires_at,
        }))
}

pub async fn get_static_site_files(
    pool: &SqlitePool,
    site_id: &str,
) -> Result<Vec<StaticSiteFile>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, String, String, i64, String)>(
        "SELECT site_id, relative_path, object_key, size, mimetype FROM static_site_files WHERE site_id = ?1 ORDER BY relative_path",
    )
    .bind(site_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(site_id, relative_path, object_key, size, mimetype)| StaticSiteFile {
                site_id,
                relative_path,
                object_key,
                size,
                mimetype,
            },
        )
        .collect())
}

pub async fn delete_static_site(pool: &SqlitePool, id: &str) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM static_sites WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

// ── Tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn setup_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect("sqlite::memory:")
            .await
            .expect("Failed to create in-memory SQLite pool");
        sqlx::query("PRAGMA foreign_keys=ON;")
            .execute(&pool)
            .await
            .unwrap();
        init_db(&pool).await.unwrap();
        pool
    }

    fn test_post(slug: &str) -> Post {
        Post {
            id: uuid::Uuid::new_v4().to_string(),
            slug: slug.to_string(),
            title: format!("Post {}", slug),
            content: format!("# Content of {}", slug),
            excerpt: format!("Excerpt of {}", slug),
            status: "published".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        }
    }

    // ── init_db ─────────────────────────────────────────────────────

    #[sqlx::test]
    async fn test_init_db_is_idempotent() {
        let pool = setup_pool().await;
        init_db(&pool).await.unwrap();
    }

    #[sqlx::test]
    async fn test_init_db_migrates_views_column() {
        // Build an "old schema" posts table (no views column) with a seeded row,
        // then let init_db probe and ALTER it into the current schema.
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect("sqlite::memory:")
            .await
            .expect("Failed to create in-memory SQLite pool");

        sqlx::query(
            r#"
            CREATE TABLE posts (
                id         TEXT PRIMARY KEY,
                slug       TEXT NOT NULL UNIQUE,
                title      TEXT NOT NULL,
                content    TEXT NOT NULL,
                excerpt    TEXT NOT NULL DEFAULT '',
                status     TEXT NOT NULL DEFAULT 'draft' CHECK(status IN ('draft','published')),
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        let post = test_post("legacy-post");
        sqlx::query(
            "INSERT INTO posts (id, slug, title, content, excerpt, status, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )
        .bind(&post.id)
        .bind(&post.slug)
        .bind(&post.title)
        .bind(&post.content)
        .bind(&post.excerpt)
        .bind(&post.status)
        .bind(&post.created_at)
        .bind(&post.updated_at)
        .execute(&pool)
        .await
        .unwrap();

        // init_db runs the probe migration: it must detect the missing column and ALTER.
        init_db(&pool).await.unwrap();

        let cols: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info('posts')")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert!(cols.contains(&"views".to_string()));

        // Pre-existing rows get the DEFAULT 0.
        assert_eq!(get_post_views(&pool, "legacy-post").await.unwrap(), Some(0));

        // And incrementing works on migrated rows.
        assert_eq!(
            increment_post_views(&pool, "legacy-post").await.unwrap(),
            Some(1)
        );
    }

    // ── create_post / get_post_by_slug ──────────────────────────────

    #[sqlx::test]
    async fn test_create_and_get_post() {
        let pool = setup_pool().await;
        let post = test_post("hello-world");
        create_post(&pool, &post).await.unwrap();

        let found = get_post_by_slug(&pool, "hello-world")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.slug, "hello-world");
        assert_eq!(found.title, "Post hello-world");
        assert_eq!(found.status, "published");
    }

    #[sqlx::test]
    async fn test_get_post_not_found() {
        let pool = setup_pool().await;
        let found = get_post_by_slug(&pool, "nonexistent").await.unwrap();
        assert!(found.is_none());
    }

    #[sqlx::test]
    async fn test_create_post_duplicate_slug() {
        let pool = setup_pool().await;
        let post = test_post("same-slug");
        create_post(&pool, &post).await.unwrap();
        let duplicate = test_post("same-slug");
        let result = create_post(&pool, &duplicate).await;
        assert!(result.is_err());
    }

    // ── post views ─────────────────────────────────────────────────

    #[sqlx::test]
    async fn test_increment_post_views() {
        let pool = setup_pool().await;
        create_post(&pool, &test_post("views-post")).await.unwrap();

        assert_eq!(
            increment_post_views(&pool, "views-post").await.unwrap(),
            Some(1)
        );
        assert_eq!(
            increment_post_views(&pool, "views-post").await.unwrap(),
            Some(2)
        );
        assert_eq!(
            increment_post_views(&pool, "views-post").await.unwrap(),
            Some(3)
        );

        assert_eq!(get_post_views(&pool, "views-post").await.unwrap(), Some(3));
    }

    #[sqlx::test]
    async fn test_post_views_none_for_draft_and_missing() {
        let pool = setup_pool().await;
        let mut draft = test_post("draft-post");
        draft.status = "draft".to_string();
        create_post(&pool, &draft).await.unwrap();

        // Draft post: neither increment nor read returns a value.
        assert_eq!(
            increment_post_views(&pool, "draft-post").await.unwrap(),
            None
        );
        assert_eq!(get_post_views(&pool, "draft-post").await.unwrap(), None);

        // Nonexistent slug: also None.
        assert_eq!(
            increment_post_views(&pool, "missing-post").await.unwrap(),
            None
        );
        assert_eq!(get_post_views(&pool, "missing-post").await.unwrap(), None);
    }

    // ── list_posts ──────────────────────────────────────────────────

    #[sqlx::test]
    async fn test_list_posts_pagination() {
        let pool = setup_pool().await;
        for i in 0..5 {
            let post = test_post(&format!("post-{}", i));
            create_post(&pool, &post).await.unwrap();
        }

        let page1 = list_posts(&pool, "published", 1, 3).await.unwrap();
        assert_eq!(page1.items.len(), 3);
        assert_eq!(page1.total, 5);
        assert_eq!(page1.page, 1);

        let page2 = list_posts(&pool, "published", 2, 3).await.unwrap();
        assert_eq!(page2.items.len(), 2);
        assert_eq!(page2.page, 2);
    }

    #[sqlx::test]
    async fn test_list_posts_empty() {
        let pool = setup_pool().await;
        let result = list_posts(&pool, "published", 1, 10).await.unwrap();
        assert!(result.items.is_empty());
        assert_eq!(result.total, 0);
    }

    #[sqlx::test]
    async fn test_list_posts_status_filter() {
        let pool = setup_pool().await;
        let mut draft = test_post("draft-post");
        draft.status = "draft".to_string();
        create_post(&pool, &test_post("published-1")).await.unwrap();
        create_post(&pool, &draft).await.unwrap();

        let published = list_posts(&pool, "published", 1, 10).await.unwrap();
        assert_eq!(published.items.len(), 1);
        assert_eq!(published.total, 1);

        let drafts = list_posts(&pool, "draft", 1, 10).await.unwrap();
        assert_eq!(drafts.items.len(), 1);
        assert_eq!(drafts.total, 1);
    }

    // ── update_post ─────────────────────────────────────────────────

    #[sqlx::test]
    async fn test_update_post_fields() {
        let pool = setup_pool().await;
        let post = test_post("to-update");
        create_post(&pool, &post).await.unwrap();

        let mut updated = post;
        updated.title = "Updated Title".to_string();
        updated.content = "# New content".to_string();
        update_post(&pool, &updated).await.unwrap();

        let found = get_post_by_slug(&pool, "to-update").await.unwrap().unwrap();
        assert_eq!(found.title, "Updated Title");
        assert_eq!(found.content, "# New content");
    }

    #[sqlx::test]
    async fn test_update_post_non_existent() {
        let pool = setup_pool().await;
        let post = test_post("ghost");
        update_post(&pool, &post).await.unwrap();
        assert!(get_post_by_slug(&pool, "ghost").await.unwrap().is_none());
    }

    // ── delete_post ─────────────────────────────────────────────────

    #[sqlx::test]
    async fn test_delete_post() {
        let pool = setup_pool().await;
        let post = test_post("to-delete");
        create_post(&pool, &post).await.unwrap();

        let deleted = delete_post(&pool, "to-delete").await.unwrap();
        assert!(deleted);
        assert!(get_post_by_slug(&pool, "to-delete")
            .await
            .unwrap()
            .is_none());
    }

    #[sqlx::test]
    async fn test_delete_post_not_found() {
        let pool = setup_pool().await;
        let deleted = delete_post(&pool, "ghost").await.unwrap();
        assert!(!deleted);
    }

    // ── set_post_status ─────────────────────────────────────────────

    #[sqlx::test]
    async fn test_set_post_status() {
        let pool = setup_pool().await;
        let post = test_post("status-test");
        create_post(&pool, &post).await.unwrap();

        set_post_status(&pool, "status-test", "draft")
            .await
            .unwrap();
        let found = get_post_by_slug(&pool, "status-test")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.status, "draft");

        set_post_status(&pool, "status-test", "published")
            .await
            .unwrap();
        let found = get_post_by_slug(&pool, "status-test")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.status, "published");
    }

    #[sqlx::test]
    async fn test_set_post_status_not_found() {
        let pool = setup_pool().await;
        let result = set_post_status(&pool, "ghost", "published").await.unwrap();
        assert!(!result);
    }

    // ── post_exists_by_slug ─────────────────────────────────────────

    #[sqlx::test]
    async fn test_post_exists() {
        let pool = setup_pool().await;
        let post = test_post("exists");
        create_post(&pool, &post).await.unwrap();
        assert!(post_exists_by_slug(&pool, "exists").await.unwrap());
        assert!(!post_exists_by_slug(&pool, "nope").await.unwrap());
    }

    // ── Tags ────────────────────────────────────────────────────────

    #[sqlx::test]
    async fn test_create_or_get_tag_new() {
        let pool = setup_pool().await;
        let tag = create_or_get_tag(&pool, "Rust", "rust").await.unwrap();
        assert_eq!(tag.name, "Rust");
        assert_eq!(tag.slug, "rust");
    }

    #[sqlx::test]
    async fn test_create_or_get_tag_existing() {
        let pool = setup_pool().await;
        let tag1 = create_or_get_tag(&pool, "Rust", "rust").await.unwrap();
        let tag2 = create_or_get_tag(&pool, "Rust", "rust").await.unwrap();
        assert_eq!(tag1.id, tag2.id); // Reuses the same ID
    }

    #[sqlx::test]
    async fn test_set_post_tags() {
        let pool = setup_pool().await;
        let post = test_post("tagged-post");
        create_post(&pool, &post).await.unwrap();

        let tags = set_post_tags(&pool, &post.id, &["Rust".to_string(), "Web".to_string()])
            .await
            .unwrap();
        assert_eq!(tags.len(), 2);

        // Update: replace with different set
        let tags = set_post_tags(&pool, &post.id, &["Rust".to_string()])
            .await
            .unwrap();
        assert_eq!(tags.len(), 1);
    }

    #[sqlx::test]
    async fn test_get_post_tags_by_slug() {
        let pool = setup_pool().await;
        let post = test_post("tagged");
        create_post(&pool, &post).await.unwrap();
        set_post_tags(&pool, &post.id, &["Rust".to_string()])
            .await
            .unwrap();

        let tags = get_post_tags_by_slug(&pool, "tagged").await.unwrap();
        assert_eq!(tags, vec!["Rust"]);
    }

    #[sqlx::test]
    async fn test_get_posts_by_tag() {
        let pool = setup_pool().await;

        let post_a = test_post("tagged-a");
        create_post(&pool, &post_a).await.unwrap();
        set_post_tags(&pool, &post_a.id, &["Rust".to_string()])
            .await
            .unwrap();

        let post_b = test_post("tagged-b");
        create_post(&pool, &post_b).await.unwrap();
        set_post_tags(&pool, &post_b.id, &["Rust".to_string()])
            .await
            .unwrap();

        let post_c = test_post("other");
        create_post(&pool, &post_c).await.unwrap();
        set_post_tags(&pool, &post_c.id, &["Go".to_string()])
            .await
            .unwrap();

        let result = get_posts_by_tag(&pool, "rust", "published", 1, 10)
            .await
            .unwrap();
        assert_eq!(result.items.len(), 2);
        assert_eq!(result.total, 2);
    }

    #[sqlx::test]
    async fn test_get_posts_by_nonexistent_tag() {
        let pool = setup_pool().await;
        let result = get_posts_by_tag(&pool, "ghost-tag", "published", 1, 10)
            .await
            .unwrap();
        assert_eq!(result.total, 0);
        assert!(result.items.is_empty());
    }

    // ── Feed / Sitemap queries ──────────────────────────────────────

    #[sqlx::test]
    async fn test_recent_published_posts_for_feed() {
        let pool = setup_pool().await;

        let mut draft = test_post("draft-post");
        draft.status = "draft".to_string();
        create_post(&pool, &draft).await.unwrap();

        let post_a = test_post("published-a");
        create_post(&pool, &post_a).await.unwrap();
        set_post_tags(&pool, &post_a.id, &["Rust".to_string()])
            .await
            .unwrap();

        // Small sleep so created_at ordering is deterministic
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let post_b = test_post("published-b");
        create_post(&pool, &post_b).await.unwrap();
        set_post_tags(&pool, &post_b.id, &["Rust".to_string(), "Go".to_string()])
            .await
            .unwrap();

        let entries = recent_published_posts_for_feed(&pool, 20).await.unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].slug, "published-b");
        assert_eq!(entries[1].slug, "published-a");
        assert_eq!(entries[0].tags, vec!["Go", "Rust"]);
        assert_eq!(entries[1].tags, vec!["Rust"]);
    }

    #[sqlx::test]
    async fn test_recent_published_posts_for_feed_limit() {
        let pool = setup_pool().await;
        for i in 0..25 {
            create_post(&pool, &test_post(&format!("post-{i:02}")))
                .await
                .unwrap();
        }

        let entries = recent_published_posts_for_feed(&pool, 20).await.unwrap();
        assert_eq!(entries.len(), 20);
        assert_eq!(entries[0].slug, "post-24");
    }

    #[sqlx::test]
    async fn test_published_posts_for_sitemap() {
        let pool = setup_pool().await;
        let mut draft = test_post("draft-post");
        draft.status = "draft".to_string();
        create_post(&pool, &draft).await.unwrap();

        let post = test_post("published-post");
        create_post(&pool, &post).await.unwrap();

        let rows = published_posts_for_sitemap(&pool).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "published-post");
        assert!(!rows[0].1.is_empty());
    }

    #[sqlx::test]
    async fn test_max_updated_at_published() {
        let pool = setup_pool().await;
        assert!(max_updated_at_published(&pool).await.unwrap().is_none());

        let post = test_post("published-post");
        create_post(&pool, &post).await.unwrap();
        let max = max_updated_at_published(&pool).await.unwrap();
        assert_eq!(max, Some(post.updated_at));
    }

    #[sqlx::test]
    async fn test_sitemap_tags() {
        let pool = setup_pool().await;

        let post_a = test_post("tagged-a");
        create_post(&pool, &post_a).await.unwrap();
        set_post_tags(&pool, &post_a.id, &["Rust".to_string()])
            .await
            .unwrap();

        let mut draft = test_post("draft-post");
        draft.status = "draft".to_string();
        create_post(&pool, &draft).await.unwrap();
        set_post_tags(&pool, &draft.id, &["Go".to_string()])
            .await
            .unwrap();

        let tags = sitemap_tags(&pool).await.unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].0, "rust");
        assert_eq!(tags[0].1, post_a.updated_at);
    }

    // ── Files ───────────────────────────────────────────────────────

    #[sqlx::test]
    async fn test_create_and_get_file() {
        let pool = setup_pool().await;
        let file = FileRecord {
            id: "f1".to_string(),
            filename: "photo.png".to_string(),
            mimetype: "image/png".to_string(),
            size: 1024,
            object_key: "/files/uuid/photo.png".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        create_file(&pool, &file).await.unwrap();

        let found = get_file(&pool, "f1").await.unwrap().unwrap();
        assert_eq!(found.filename, "photo.png");
        assert_eq!(found.mimetype, "image/png");
        assert_eq!(found.size, 1024);
    }

    #[sqlx::test]
    async fn test_get_file_not_found() {
        let pool = setup_pool().await;
        assert!(get_file(&pool, "nonexistent").await.unwrap().is_none());
    }

    #[sqlx::test]
    async fn test_delete_file_record() {
        let pool = setup_pool().await;
        let file = FileRecord {
            id: "f-del".to_string(),
            filename: "del.txt".to_string(),
            mimetype: "text/plain".to_string(),
            size: 100,
            object_key: "/files/uuid/del.txt".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        create_file(&pool, &file).await.unwrap();
        assert!(delete_file_record(&pool, "f-del").await.unwrap());
        assert!(get_file(&pool, "f-del").await.unwrap().is_none());
    }

    #[sqlx::test]
    async fn test_delete_file_not_found() {
        let pool = setup_pool().await;
        assert!(!delete_file_record(&pool, "nonexistent").await.unwrap());
    }

    #[sqlx::test]
    async fn test_link_and_get_post_files() {
        let pool = setup_pool().await;
        let post = test_post("file-post");
        create_post(&pool, &post).await.unwrap();

        let file = FileRecord {
            id: "f-link".to_string(),
            filename: "img.png".to_string(),
            mimetype: "image/png".to_string(),
            size: 512,
            object_key: "/files/uuid/img.png".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        create_file(&pool, &file).await.unwrap();
        link_post_file(&pool, &post.id, "f-link").await.unwrap();

        let files = get_post_files(&pool, &post.id).await.unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].filename, "img.png");
    }

    #[sqlx::test]
    async fn test_link_post_file_idempotent() {
        let pool = setup_pool().await;
        let post = test_post("idempotent");
        create_post(&pool, &post).await.unwrap();

        let file = FileRecord {
            id: "f-dup".to_string(),
            filename: "d.png".to_string(),
            mimetype: "image/png".to_string(),
            size: 100,
            object_key: "/files/uuid/d.png".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        create_file(&pool, &file).await.unwrap();

        link_post_file(&pool, &post.id, "f-dup").await.unwrap();
        link_post_file(&pool, &post.id, "f-dup").await.unwrap();

        let files = get_post_files(&pool, &post.id).await.unwrap();
        assert_eq!(files.len(), 1);
    }

    #[sqlx::test]
    async fn test_get_orphan_files() {
        let pool = setup_pool().await;
        let file = FileRecord {
            id: "f-orphan".to_string(),
            filename: "orphan.txt".to_string(),
            mimetype: "text/plain".to_string(),
            size: 50,
            object_key: "/files/uuid/orphan.txt".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        create_file(&pool, &file).await.unwrap();

        let orphans = get_orphan_files(&pool).await.unwrap();
        assert_eq!(orphans.len(), 1);

        // Link it to a post, now it should not be orphan
        let post = test_post("linked");
        create_post(&pool, &post).await.unwrap();
        link_post_file(&pool, &post.id, "f-orphan").await.unwrap();

        let orphans = get_orphan_files(&pool).await.unwrap();
        assert_eq!(orphans.len(), 0);
    }

    // ── API Keys ────────────────────────────────────────────────────

    #[sqlx::test]
    async fn test_verify_api_key_valid() {
        let pool = setup_pool().await;
        let hash = "abcdef123456";
        seed_api_key(&pool, hash, "test-key").await.unwrap();
        assert!(verify_api_key(&pool, hash).await.unwrap());
    }

    #[sqlx::test]
    async fn test_verify_api_key_invalid() {
        let pool = setup_pool().await;
        assert!(!verify_api_key(&pool, "nonexistent").await.unwrap());
    }

    #[sqlx::test]
    async fn test_verify_api_key_disabled() {
        let pool = setup_pool().await;
        let hash = "disabled-key-hash";
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO api_keys (id, key_hash, name, enabled, created_at) VALUES (?1, ?2, ?3, 0, ?4)",
        )
        .bind(&id)
        .bind(hash)
        .bind("disabled")
        .bind(&now)
        .execute(&pool)
        .await
        .unwrap();

        assert!(!verify_api_key(&pool, hash).await.unwrap());
    }

    #[sqlx::test]
    async fn test_seed_api_key_idempotent() {
        let pool = setup_pool().await;
        let hash = "seed-test-hash";
        seed_api_key(&pool, hash, "first").await.unwrap();
        seed_api_key(&pool, hash, "first").await.unwrap(); // should be idempotent
        assert!(verify_api_key(&pool, hash).await.unwrap());
    }

    // ── Cascade deletes ────────────────────────────────────────────

    #[sqlx::test]
    async fn test_delete_post_cascades_post_tags() {
        let pool = setup_pool().await;
        let post = test_post("cascade");
        create_post(&pool, &post).await.unwrap();
        set_post_tags(&pool, &post.id, &["Rust".to_string()])
            .await
            .unwrap();

        delete_post(&pool, "cascade").await.unwrap();

        let tags = get_post_tags_by_slug(&pool, "cascade").await.unwrap();
        assert!(tags.is_empty());
    }

    // ── Static Sites ────────────────────────────────────────────────

    #[sqlx::test]
    async fn test_create_and_get_static_site() {
        let pool = setup_pool().await;
        let site = create_static_site(&pool, "index.html", 7.0).await.unwrap();

        let found = get_static_site(&pool, &site.id).await.unwrap().unwrap();
        assert_eq!(found.entry, "index.html");
        assert_eq!(found.id, site.id);
    }

    #[sqlx::test]
    async fn test_get_static_site_not_found() {
        let pool = setup_pool().await;
        let found = get_static_site(&pool, "nonexistent").await.unwrap();
        assert!(found.is_none());
    }

    #[sqlx::test]
    async fn test_static_site_files_roundtrip() {
        let pool = setup_pool().await;
        let site = create_static_site(&pool, "index.html", 7.0).await.unwrap();

        create_static_site_file(
            &pool,
            &site.id,
            "js/app.js",
            "/sites/uuid/js/app.js",
            512,
            "application/javascript",
        )
        .await
        .unwrap();
        create_static_site_file(
            &pool,
            &site.id,
            "css/style.css",
            "/sites/uuid/css/style.css",
            256,
            "text/css",
        )
        .await
        .unwrap();

        let files = get_static_site_files(&pool, &site.id).await.unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].relative_path, "css/style.css");
        assert_eq!(files[1].relative_path, "js/app.js");
        assert_eq!(files[1].size, 512);
    }

    #[sqlx::test]
    async fn test_delete_static_site() {
        let pool = setup_pool().await;
        let site = create_static_site(&pool, "index.html", 7.0).await.unwrap();
        assert!(delete_static_site(&pool, &site.id).await.unwrap());
        assert!(get_static_site(&pool, &site.id).await.unwrap().is_none());
    }

    #[sqlx::test]
    async fn test_delete_static_site_not_found() {
        let pool = setup_pool().await;
        let deleted = delete_static_site(&pool, "nonexistent").await.unwrap();
        assert!(!deleted);
    }

    #[sqlx::test]
    async fn test_delete_static_site_cascades_files() {
        let pool = setup_pool().await;
        let site = create_static_site(&pool, "index.html", 7.0).await.unwrap();
        create_static_site_file(
            &pool,
            &site.id,
            "index.html",
            "/sites/uuid/index.html",
            1024,
            "text/html",
        )
        .await
        .unwrap();

        delete_static_site(&pool, &site.id).await.unwrap();
        let files = get_static_site_files(&pool, &site.id).await.unwrap();
        assert!(files.is_empty());
    }

    #[sqlx::test]
    async fn test_static_site_expires_at() {
        let pool = setup_pool().await;
        let site = create_static_site(&pool, "index.html", 7.0).await.unwrap();

        let created = chrono::DateTime::parse_from_rfc3339(&site.created_at)
            .unwrap()
            .with_timezone(&chrono::Utc);
        let expires = chrono::DateTime::parse_from_rfc3339(&site.expires_at)
            .unwrap()
            .with_timezone(&chrono::Utc);
        let diff = (expires - created).num_days();
        assert_eq!(diff, 7);
    }

    #[sqlx::test]
    async fn test_static_site_fractional_retention() {
        let pool = setup_pool().await;
        // 0.5 days = 12 hours = 43_200 seconds, rounded to whole seconds
        let site = create_static_site(&pool, "index.html", 0.5).await.unwrap();

        let created = chrono::DateTime::parse_from_rfc3339(&site.created_at)
            .unwrap()
            .with_timezone(&chrono::Utc);
        let expires = chrono::DateTime::parse_from_rfc3339(&site.expires_at)
            .unwrap()
            .with_timezone(&chrono::Utc);
        let diff = (expires - created).num_seconds();
        assert_eq!(diff, 43_200);
    }

    #[sqlx::test]
    async fn test_create_static_site_file_duplicate() {
        let pool = setup_pool().await;
        let site = create_static_site(&pool, "index.html", 7.0).await.unwrap();

        create_static_site_file(
            &pool,
            &site.id,
            "js/app.js",
            "/sites/uuid/js/app.js",
            512,
            "application/javascript",
        )
        .await
        .unwrap();

        let result = create_static_site_file(
            &pool,
            &site.id,
            "js/app.js",
            "/sites/uuid/js/app.js",
            512,
            "application/javascript",
        )
        .await;
        assert!(result.is_err());
    }
}
