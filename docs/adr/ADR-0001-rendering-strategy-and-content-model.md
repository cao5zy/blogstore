# ADR-0001: Rendering Strategy and Content Model

**Status:** Accepted  
**Date:** 2026-06-30  
**Tags:** rendering, templating, content, seo

## Context

BlogStore needs to render blog posts from Markdown content into HTML pages served to readers, and also provide JSON responses for the CLI and API. Several rendering approaches were considered.

## Decision

### Rendering: Server-Side Rendering (SSR) with Axum HTML responses

- Public routes return full HTML pages rendered server-side via Axum's `IntoResponse`.
- API routes return JSON for programmatic access (CLI).
- No client-side rendering or JavaScript framework — the blog is read-only HTML.

### Markdown Engine: comrak with GFM extensions

- [comrak](https://github.com/kivikakk/comrak) (v0.29) renders Markdown to HTML.
- GFM extensions enabled: tables, task lists, strikethrough, autolink, footnotes, tag filter.
- `github_pre_lang` enabled for fenced code blocks with language classes.
- XSS prevention relies on comrak's default tag filter (strips dangerous HTML tags).

### Content Storage: Raw Markdown in SQLite

- Post body is stored as raw Markdown in the `posts.content` column.
- Markdown is rendered to HTML at read time (server-side).
- This preserves the ability to export raw Markdown and avoids HTML↔Markdown migration issues.

### Template Engine: minijinja

- [minijinja](https://github.com/mitsuhiko/minijinja) (v2) — a Rust reimplementation of Jinja2.
- Templates are embedded into the binary via `rust-embed` for zero runtime dependencies.
- 5 templates: `base.html` (layout), `index.html` (post list), `post.html` (single post), `tag.html` (tag filter), `archive.html` (full archive).

### SEO

- Open Graph meta tags on every page (title, description, type, URL).
- JSON-LD `BlogPosting` schema on single post pages.
- `meta description` tag with post excerpt.

### BASE_URL for Subpath Deployment

- A `server.base_url` config option (empty string by default).
- All template links prepend `base_url` so the blog works behind an nginx subpath (e.g., `/blog`).
- Image/file URLs in rendered HTML also receive the `base_url` prefix at render time.

### Static Assets

- CSS is embedded via `rust-embed` and served at `/static/style.css`.
- Default theme with light/dark mode via `prefers-color-scheme`.
- Responsive layout with max-width 720px content area.

## Consequences

- Pro: No JavaScript runtime needed; fast page loads.
- Pro: Raw Markdown is always available for export/backup.
- Pro: Templates are type-safe (Rust structs with Serialize).
- Pro: Full SEO control with Open Graph and JSON-LD.
- Con: Markdown rendering overhead on every request (mitigated by caching, see ADR-0005).
- Con: Adding new templates requires a code change and recompile.
