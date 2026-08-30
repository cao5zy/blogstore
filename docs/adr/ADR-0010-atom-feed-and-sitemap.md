# ADR-0010: Atom Feed and Sitemap

**Status:** Accepted
**Date:** 2026-09-01
**Revised:** 2026-09-02 — Added a visible footer subscription link (inline SVG RSS icon + "RSS 订阅" text, pointing to `{base_url}/atom.xml`) on every page. Head auto-discovery alone is invisible to non-technical readers: modern browsers no longer surface feed discovery, so a plain footer link is the only user-facing subscription entry.
**Tags:** seo, feed, sitemap, caching, routing

## Context

BlogStore already invests in discoverability for human visitors (Open Graph tags, JSON-LD structured data, clean URLs — see ADR-0001), but offers no machine-readable subscription or crawling surface:

- There is no feed. Readers cannot subscribe; feed readers, aggregators, and newsletter tools have nothing to consume. For the target audience (technical authors and their readers), this is a table-stakes gap.
- There is no sitemap. Search engines can only discover posts by following links.

Constraints inherited from the existing architecture:

- Public pages are SSR HTML, cached in an in-memory moka cache keyed by path, with global invalidation on write paths (ADR-0005). View counts are incremented only in the post page handler, outside the cache.
- `base_url` is a **path prefix** for subpath deployment (e.g. `/blog`), not an origin. The project has no configured public origin; OG tags currently emit relative URLs.
- The timeline is `created_at` (upload time). Frontmatter `date` is **not persisted** to the database at all (the README previously described it as "display only", which was inaccurate — it is ignored).
- Static sites (ADR-0009) live under a configurable prefix, have expiry semantics, and are served with CSP sandboxing.
- The project favors minimal dependencies and YAGNI.

Atom and Sitemap both require absolute URLs by specification, while the server only knows a path prefix. This is addressed below with a new optional `site.public_url` setting.

## Decision

### 1. Feed format: Atom 1.0 only

Generate **Atom 1.0 (RFC 4287)** only. Do not implement RSS 2.0.

Rationale: dates are already ISO 8601 strings, which Atom uses natively; RSS 2.0 would require RFC 822 conversion and the `content:encoded` namespace. Modern readers (Feedly, Inoreader, NetNewsWire, Thunderbird) all consume Atom. Dual formats would duplicate serializers, Content-Types, discovery links, and tests for marginal legacy benefit. If RSS 2.0 is ever demanded, a thin serializer can be added later without changing the data queries.

### 2. Routes

| Route | Behavior |
|---|---|
| `GET /atom.xml` | Canonical Atom document; feed-level `<link rel="self">` points here |
| `GET /feed.xml` | Alias: same handler, same body, same Content-Type (not a redirect) |
| `GET /sitemap.xml` | Sitemap (sitemaps.org 0.9) |

- All three are registered on the public route set and are nested under `base_url` like all other routes.
- `/feed.xml` is an alias (identical body), not a 301: some feed readers handle XML redirects poorly.
- No `/rss.xml` (there is no RSS document to serve).
- `base.html` `<head>` gains an auto-discovery tag:
  `<link rel="alternate" type="application/atom+xml" title="{site name}" href="{base_url}/atom.xml">`.
- The `static_sites.prefix` reserved-segment validation additionally rejects `atom.xml`, `feed.xml`, and `sitemap.xml`.

### 3. Feed content

- The 20 most recent **published** posts, ordered `created_at DESC` (consistent with home/archive/tag listings). Hard-coded limit; not configurable.
- `<summary>` carries the stored plain-text excerpt. No full-content HTML: rendered content references files via path-relative URLs (`{base_url}/api/files/...`), which would break when a reader fetches the feed from another origin; full-text feeds depend on proper absolute-URL rewriting and are deferred.
- Per entry: `<published>` = `created_at`, `<updated>` = `updated_at` (so edits refresh entries in readers), `<id>` = the post's URL, one `<category>` per tag.
- Feed-level `<updated>` = max `updated_at` among included entries; generation time when the blog is empty. Feed-level `<author><name>` = `site.name` (the content model has no per-post author).
- Drafts are excluded (`status = 'published'` in all syndication queries).

### 4. Ordering and time semantics: unchanged

This ADR does **not** introduce ordering by frontmatter `date`, and does not add a `published_at` column. `date` is not persisted; making it usable would require a schema change, upload-time parsing/normalization, backfill limits, and YAML type-safety fixes (unquoted YAML dates parse as timestamps and can fail string deserialization). That is a separate content-model change. Until then, feed and pages share one semantics: time = upload time. Feed and page listings must never disagree on ordering.

### 5. Sitemap scope

Included:

| URL | lastmod |
|---|---|
| `/` | max `updated_at` of published posts (omitted when empty) |
| `/archive` | same as above |
| `/posts/{slug}` for each published post | that post's `updated_at` |
| `/tags/{tag_slug}` for tags with ≥1 published post | max `updated_at` among the tag's published posts |

Excluded: pagination (`/?page=N`), drafts, `/api/*`, `/static/*`, `/{static_sites_prefix}/*` (expiring, sandboxed, UUID-keyed content would pollute the index with 410s).

No `changefreq` / `priority` (ignored by Google).

### 6. Caching and view counts

- Reuse the existing moka HTML cache. Keys: `/atom.xml` and `/sitemap.xml` (following the existing `cache_key()` convention with `base_url`). `/feed.xml` shares the `/atom.xml` cache entry.
- Write paths already call `invalidate_all()`; no new invalidation logic.
- Syndication handlers are separate from the post page handler and must never call view-count functions. Integration tests assert views do not change after fetching feed/sitemap.
- No `Cache-Control` header (consistent with HTML pages; intermediaries must not outlive server-side invalidation).

### 7. XML generation

Hand-written string construction in a new server handler module with a small `xml_escape` (`& < > " '`). No new crate (quick-xml rejected: two fixed small schemas do not justify a dependency), no minijinja templates (XML declaration/escaping/content-type friction outweighs template reuse). Pure functions enable direct unit tests for escaping and empty output.

Data access: narrow queries in core (e.g. recent published posts returning slug/title/excerpt/tags/created_at/updated_at; sitemap queries for posts and per-tag max `updated_at`). The JSON API `PostSummary` is not modified.

### 8. Absolute URLs: new optional `site.public_url`

New optional configuration:

```toml
[site]
public_url = "https://example.com"  # origin only, no path, no trailing slash
```

- Absolute URL = `public_url` + `base_url` + path. Used for Atom `<id>`/`<link href>` and sitemap `<loc>`.
- When unset: endpoints still return 200 with path-absolute URLs, and the server logs a startup warning. Local development is not blocked; production deployments should set it.
- The origin is never inferred from `Host` / `X-Forwarded-Proto`: cache keys do not include the origin, so request-derived hosts would cross-contaminate cached XML.

### 9. Empty blog, Content-Types, drafts

| Item | Value |
|---|---|
| Atom Content-Type | `application/atom+xml; charset=utf-8` (both `/atom.xml` and `/feed.xml`) |
| Sitemap Content-Type | `application/xml; charset=utf-8` |
| Empty blog Atom | `200` with a valid empty `<feed>` (title/id/updated/author, no entries) |
| Empty blog sitemap | `200` with a urlset containing at least `/` and `/archive` |
| Drafts | excluded from all syndication output |

An empty feed returning 404 would be interpreted by readers as a dead subscription.

## Alternatives considered

- **RSS 2.0 or dual formats:** RFC 822 date conversion plus duplicated serializers/tests; modern readers accept Atom. The `/feed.xml` alias covers path habits.
- **Full-content feed:** relative file URLs break in readers; depends on absolute-URL rewriting. Deferred.
- **Ordering by frontmatter `date` (feed-only or site-wide):** `date` is not in the database; YAML type safety issues; feed and page listings would diverge. Deferred to a content-model ADR.
- **Deriving the origin from request headers:** cache-key contamination across hosts.
- **quick-xml or XML templates:** fixed small schemas; dependency and escaping friction not justified.
- **Including static sites or pagination in the sitemap:** expiring/duplicate URLs pollute indexes.
- **`/robots.txt`:** deferred — with `base_url` subpath deployment the conventional origin-root robots.txt belongs to the reverse proxy operator, not this app.

## Consequences

Positive:

- Completes the discovery chain: HTML head auto-discovery + visible footer subscription link → Atom feed → post URLs; sitemap gives crawlers the full public URL set.
- Compatible with the existing cache/auth/subpath model; view counts remain isolated by construction.
- Atom aligns with existing ISO 8601 timestamps; small test surface.

Negative / accepted debt:

- Without `public_url` configured, feed/sitemap URLs are path-absolute and technically incomplete per spec (same existing debt as OG tags; readers are more sensitive).
- Excerpt-only feed is a worse experience for readers who expect full text in their reader; post views may be lower than full-text feeds.
- Backdated posts appear by upload time (consistent with the home page, but authors may not expect it).
- `/feed.xml` serves Atom MIME; clients hard-checking `application/rss+xml` will still complain.

Follow-ups (explicitly out of scope here):

- `published_at` column + site-wide ordering by author date (requires YAML date type-safety fixes first).
- Full-content feed option (requires absolute-URL rewriting, benefits from `public_url`).
- `/robots.txt` and using `public_url` to fix OG/JSON-LD absolute URLs.
