# ADR-0006: CLI Tool Design

**Status:** Accepted  
**Date:** 2026-06-30  
**Tags:** cli, interface

## Context

Content authors need a command-line tool to upload Obsidian Markdown files, manage blog posts, and configure the system. The CLI should integrate with Obsidian's Markdown format and support a smooth publishing workflow.

## Decision

### CLI Framework: clap

- [clap](https://github.com/clap-rs/clap) v4 with `derive` feature.
- Single binary: `blogstore-cli` (named `blogstore` at runtime).

### Commands

| Command | Description |
|---------|-------------|
| `upload <file>` | Upload a single Obsidian markdown file (draft by default) |
| `upload <file> --publish` | Upload and publish immediately |
| `upload <file> --update` | Update an existing post (matched by slug) |
| `publish <slug>` | Publish a draft post |
| `unpublish <slug>` | Unpublish a published post |
| `delete <slug>` | Delete a post |
| `list` | List published posts |
| `list --status draft` | List draft posts |
| `show <slug>` | Show post details |
| `show <slug> --content` | Show raw Markdown content |
| `init` | Generate a default `blogstore.toml` |
| `config` | Show current connection configuration |

### Upload Workflow

The `upload` command is the primary content ingestion path:

1. **Read** the Markdown file.
2. **Parse frontmatter** (YAML between `---` delimiters) using `serde_yaml`.
3. **Determine slug** via the priority chain: `frontmatter.slug > frontmatter.aliases[0] > slugify(title)`.
4. **Scan for images** in the Markdown body using regex `!\[([^\]]*)\]\(([^)]+)\)`.
5. **Resolve image paths** — tries:
   - Absolute path or path relative to current directory.
   - Path relative to the `.md` file's directory.
   - Common Obsidian attachment directories: `attachments/`, `_resources/`, `assets/`.
6. **Upload images** to server API (`POST /api/files`) as base64-encoded JSON.
7. **Replace image paths** in content with API paths: `![](/api/files/{file_id})`.
8. **Upload post** to server API (`POST /api/posts` or `PUT /api/posts/{slug}` for updates).
9. Print the slug on success.

### Configuration Sources

CLI config is loaded with this priority (highest wins):

1. Environment variables with `BLOGSTORE_CLI_` prefix (e.g., `BLOGSTORE_CLI_SERVER_API_URL`).
2. Environment variables with `BLOGSTORE_` prefix (e.g., `BLOGSTORE_SERVER_API_URL`, `BLOGSTORE_AUTH_API_KEY`).
3. Local `blogstore.toml` in current directory.
4. Global config at `~/.config/blogstore/config.toml`.
5. Defaults: `http://localhost:8080` for API URL, empty API key.

### HTTP Client

- [reqwest](https://github.com/seanmonstar/reqwest) v0.12 with JSON support.
- Uses `Authorization: Bearer <key>` header for all requests.
- Deserializes responses into shared types from `blogstore-core::models`.
- Returns descriptive errors on non-success HTTP status codes.

## Consequences

- Pro: Single-command upload handles images, frontmatter, and publishing.
- Pro: Obsidian-first design matches the primary use case.
- Pro: Multiple config sources allow flexible setups (global key in `~/.config`, per-project overrides).
- Pro: `init` command makes setup discoverable.
- Con: Base64 image encoding for upload adds overhead (~33%) for large images.
- Con: Upload is sequential (one image at a time) — slow for image-heavy posts.
- Con: Only supports local image files; remote images in markdown are left as-is.
