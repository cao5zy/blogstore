# ADR-0004: File Storage Backend Abstraction

**Status:** Accepted  
**Date:** 2026-06-30  
**Tags:** storage, minio, s3

## Context

BlogStore stores media files (images, videos) referenced in blog posts. The storage needs to be scalable, accessible via HTTP, and swappable between different providers.

## Decision

### StorageBackend Trait

An async trait abstracting file operations:

```rust
#[async_trait]
pub trait StorageBackend: Send + Sync {
    async fn put(&self, key: &str, data: &[u8], content_type: &str) -> Result<(), StorageError>;
    async fn get(&self, key: &str) -> Result<(Vec<u8>, String), StorageError>;
    async fn delete(&self, key: &str) -> Result<(), StorageError>;
}
```

### Implementation: MinioBackend (S3-compatible)

- Uses `aws-sdk-s3` v1 with `force_path_style = true` (required for MinIO compatibility).
- Auto-creates the bucket on startup (if it doesn't exist).
- Credentials configured via endpoint, access key, secret key.
- Default region: `us-east-1` (irrelevant for MinIO but required by S3 SDK).

### Object Key Design

Objects are stored with flat key structure:

```
/files/{uuid}/{filename}
```

- `uuid` — unique file ID (same UUID stored in the `files` database table).
- `filename` — original filename for readability when accessed directly.

### File Access Path: API Proxy

Files are served through the BlogStore server via a public API endpoint:

```
GET /api/files/{file_id}
```

- The handler looks up the `file_id` in the database, retrieves the object key, fetches from MinIO/S3, and returns the file with the correct Content-Type and Cache-Control headers.
- This abstracts the storage backend from readers — they never access MinIO directly.
- Cache-Control: `public, max-age=86400` (24 hours).

### Upload Flow (CLI)

1. CLI scans Markdown for `![](path/to/image.png)` references.
2. Resolves paths: tries absolute path, relative to `.md` file, and common Obsidian attachment directories (`attachments/`, `_resources/`, `assets/`).
3. Uploads each file to the server API (`POST /api/files`) as base64-encoded JSON.
4. Server uploads to MinIO, saves file record to database.
5. CLI replaces image paths in the Markdown body with `/api/files/{file_id}`.
6. Finally uploads the post with modified content and associated file IDs.

## Consequences

- Pro: Backend is swappable — could use AWS S3, DigitalOcean Spaces, or any S3-compatible storage.
- Pro: API proxy means readers never need MinIO credentials.
- Pro: File access is cacheable and goes through the same HTTPS domain.
- Pro: Flat key structure avoids path traversal issues.
- Con: File serving adds a hop through the application server.
- Con: Requires MinIO (or S3-compatible service) — additional infrastructure dependency.
- Con: Base64 encoding for uploads adds ~33% overhead (acceptable for typical blog image sizes).
