# ADR-0008: Unicode-Safe String Truncation

**Status:** Accepted  
**Date:** 2026-08-26  
**Tags:** core, string-processing, unicode

## Context

BlogStore processes user-generated content (blog posts) that frequently contains multi-byte Unicode characters — CJK (Chinese, Japanese, Korean) text, emoji, and mixed-language content. Rust's `&str` slicing uses byte indexing, which panics when the index falls inside a multi-byte character:

```rust
let s = "你好世界";
let truncated = &s[..5]; // PANIC: byte 5 is inside '好' (bytes 3..6)
```

This caused a production panic in `generate_excerpt()` when processing Chinese blog content, crashing the server thread and breaking the upload flow.

## Decision

### Primitive Function

All string truncation in the project **must** use `blogstore_core::rendering::truncate_at_char_boundary`:

```rust
pub fn truncate_at_char_boundary(s: &str, max_chars: usize) -> &str
```

This function:
- Takes a character count (not byte count) as the limit
- Returns a `&str` slice that is always valid UTF-8
- Is safe for ASCII, CJK, emoji, and any Unicode text
- Returns the original string unchanged when `max_chars >= char_count`

### Usage Rule

**Never** use direct byte-index slicing (`&s[..n]`) on strings that may contain non-ASCII content. This includes:

- User-generated content (post body, titles, excerpts)
- File names and paths
- Tags and metadata
- Any string from external input

Instead, call `truncate_at_char_boundary(s, n)` or use `char_indices()` to compute safe byte boundaries.

### Higher-Level Functions

Functions like `generate_excerpt()` build on this primitive — they handle markdown stripping, word-boundary breaking, and ellipsis appending, but delegate the actual character-safe slicing to `truncate_at_char_boundary`.

## Consequences

- **Positive:** Eliminates an entire class of UTF-8 panic bugs; single source of truth for truncation logic; well-tested with ASCII, CJK, emoji, and mixed content.
- **Positive:** Returns `&str` (zero-copy), so callers can decide whether to `.to_string()` or keep borrowing.
- **Negative:** Slightly more verbose than `&s[..n]` — but the safety trade-off is mandatory.
