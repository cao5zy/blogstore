use comrak::{markdown_to_html, ComrakOptions};
use minijinja::Environment;
use serde::Serialize;
use serde_yaml;
use tracing::warn;

use crate::models::Frontmatter;

// ── Markdown Rendering ─────────────────────────────────────────

/// Render Markdown to HTML using comrak with GFM extensions.
pub fn render_markdown(markdown: &str) -> String {
    let mut options = ComrakOptions::default();
    options.extension.table = true;
    options.extension.tasklist = true;
    options.extension.strikethrough = true;
    options.extension.tagfilter = true;
    options.extension.autolink = true;
    options.extension.footnotes = true;
    options.render.hardbreaks = false;
    options.render.github_pre_lang = true;
    options.parse.smart = true;

    markdown_to_html(markdown, &options)
}

// ── Frontmatter Parsing ────────────────────────────────────────

/// Parse YAML frontmatter from a Markdown file.
///
/// Returns `(Frontmatter, body)` where `body` is the content after the frontmatter.
/// If no valid frontmatter is found, returns `(Frontmatter::default(), content)`.
pub fn parse_frontmatter(content: &str) -> (Frontmatter, String) {
    // Look for opening `---` at the very start
    let content = content.trim_start();
    if !content.starts_with("---") {
        return (Frontmatter::default(), content.to_string());
    }

    // Find the closing `---`
    let end = content[3..].find("\n---").map(|pos| pos + 3);

    match end {
        Some(end_pos) => {
            let yaml_str = &content[3..end_pos].trim();
            let body = content[end_pos + 4..].trim_start().to_string();

            match serde_yaml::from_str::<Frontmatter>(yaml_str) {
                Ok(fm) => (fm, body),
                Err(e) => {
                    warn!("Failed to parse frontmatter YAML: {e}");
                    (Frontmatter::default(), content.to_string())
                }
            }
        }
        None => {
            // Opening `---` without closing — treat as regular content
            (Frontmatter::default(), content.to_string())
        }
    }
}

/// Truncate a string at a character boundary.
///
/// Returns a slice of the input string containing at most `max_chars` characters.
/// This function is safe for all Unicode text, including multi-byte characters
/// like CJK (Chinese, Japanese, Korean) and emoji.
///
/// # Examples
///
/// ```
/// use blogstore_core::rendering::truncate_at_char_boundary;
///
/// assert_eq!(truncate_at_char_boundary("Hello world", 5), "Hello");
/// assert_eq!(truncate_at_char_boundary("你好世界", 2), "你好");
/// assert_eq!(truncate_at_char_boundary("🎉🎊🎈", 2), "🎉🎊");
/// ```
pub fn truncate_at_char_boundary(s: &str, max_chars: usize) -> &str {
    let char_count = s.chars().count();
    if char_count <= max_chars {
        s
    } else {
        let byte_boundary: usize = s
            .char_indices()
            .nth(max_chars)
            .map(|(i, _)| i)
            .unwrap_or(s.len());
        &s[..byte_boundary]
    }
}

/// Generate an excerpt from body text.
pub fn generate_excerpt(body: &str, max_chars: usize) -> String {
    let plain = body
        .replace(|c: char| c == '#' || c == '*' || c == '`' || c == '>', "")
        .trim()
        .to_string();

    let char_count = plain.chars().count();
    if char_count <= max_chars {
        plain
    } else {
        let mut excerpt = truncate_at_char_boundary(&plain, max_chars).to_string();
        if let Some(last_space) = excerpt.rfind(' ') {
            excerpt.truncate(last_space);
        }
        excerpt.push_str("...");
        excerpt
    }
}

/// Slugify a title string into a URL-safe slug.
pub fn slugify(title: &str) -> String {
    let slug: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else if c.is_whitespace() {
                '-'
            } else {
                ' '
            }
        })
        .collect();

    let slug: String = slug
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .trim_matches('-')
        .to_string();

    // Collapse consecutive hyphens
    let mut collapsed = String::with_capacity(slug.len());
    let mut prev_is_hyphen = false;
    for ch in slug.chars() {
        if ch == '-' {
            if prev_is_hyphen {
                continue;
            }
            prev_is_hyphen = true;
        } else {
            prev_is_hyphen = false;
        }
        collapsed.push(ch);
    }

    if collapsed.is_empty() {
        "untitled".to_string()
    } else {
        collapsed
    }
}

// ── Template Rendering ─────────────────────────────────────────

/// A template engine wrapper backed by minijinja.
pub struct TemplateEngine {
    env: Environment<'static>,
}

impl TemplateEngine {
    /// Create a new engine and register all templates.
    pub fn new(templates: Vec<(String, String)>) -> Self {
        let mut env = Environment::new();
        for (name, content) in templates {
            env.add_template_owned(name.to_string(), content.to_string())
                .unwrap_or_else(|e| {
                    panic!("Failed to load template '{name}': {e}")
                });
        }
        Self { env }
    }

    /// Render a template with the given context.
    pub fn render<T: Serialize>(
        &self,
        template_name: &str,
        context: &T,
    ) -> Result<String, String> {
        let tmpl = self
            .env
            .get_template(template_name)
            .map_err(|e| format!("Template '{template_name}' not found: {e}"))?;

        tmpl.render(context)
            .map_err(|e| format!("Template render failed: {e}"))
    }
}

// ── Template context types ─────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct PageContext {
    pub base_url: String,
    pub site_name: String,
    pub site_description: String,
}

#[derive(Debug, Serialize)]
pub struct IndexContext {
    pub base: PageContext,
    pub posts: Vec<super::models::PostSummary>,
    pub page: i64,
    pub total_pages: i64,
    pub has_next: bool,
    pub has_prev: bool,
}

#[derive(Debug, Serialize)]
pub struct PostPageContext {
    pub base: PageContext,
    pub post: super::models::PostDetail,
}

#[derive(Debug, Serialize)]
pub struct TagPageContext {
    pub base: PageContext,
    pub tag_name: String,
    pub posts: Vec<super::models::PostSummary>,
    pub page: i64,
    pub total_pages: i64,
    pub has_next: bool,
    pub has_prev: bool,
}

#[derive(Debug, Serialize)]
pub struct ArchiveContext {
    pub base: PageContext,
    pub posts: Vec<super::models::PostSummary>,
}

#[derive(Debug, Serialize)]
pub struct NotFoundContext {
    pub base: PageContext,
}

// ── Tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── slugify ──────────────────────────────────────────────────────

    #[test]
    fn test_slugify_basic() {
        assert_eq!(slugify("Hello World"), "hello-world");
    }

    #[test]
    fn test_slugify_chinese() {
        assert_eq!(slugify("你好世界"), "你好世界");
    }

    #[test]
    fn test_slugify_special_chars() {
        assert_eq!(slugify("Hello! World? #2024"), "hello-world-2024");
    }

    #[test]
    fn test_slugify_multiple_spaces() {
        assert_eq!(slugify("hello    world"), "hello-world");
    }

    #[test]
    fn test_slugify_leading_trailing_hyphens() {
        assert_eq!(slugify("--hello-world--"), "hello-world");
    }

    #[test]
    fn test_slugify_uppercase() {
        assert_eq!(slugify("HELLO WORLD"), "hello-world");
    }

    #[test]
    fn test_slugify_empty() {
        assert_eq!(slugify(""), "untitled");
    }

    #[test]
    fn test_slugify_only_special() {
        assert_eq!(slugify("!!! ???"), "untitled");
    }

    #[test]
    fn test_slugify_keep_underscores() {
        assert_eq!(slugify("hello_world"), "hello_world");
    }

    // ── truncate_at_char_boundary ────────────────────────────────────

    #[test]
    fn test_truncate_ascii() {
        assert_eq!(truncate_at_char_boundary("Hello world", 5), "Hello");
    }

    #[test]
    fn test_truncate_ascii_exact() {
        assert_eq!(truncate_at_char_boundary("Hello", 5), "Hello");
    }

    #[test]
    fn test_truncate_ascii_shorter() {
        assert_eq!(truncate_at_char_boundary("Hi", 10), "Hi");
    }

    #[test]
    fn test_truncate_chinese() {
        assert_eq!(truncate_at_char_boundary("你好世界测试", 3), "你好世");
    }

    #[test]
    fn test_truncate_chinese_exact() {
        assert_eq!(truncate_at_char_boundary("你好世界", 4), "你好世界");
    }

    #[test]
    fn test_truncate_mixed() {
        assert_eq!(truncate_at_char_boundary("Hello你好World", 7), "Hello你好");
    }

    #[test]
    fn test_truncate_emoji() {
        assert_eq!(truncate_at_char_boundary("🎉🎊🎈🎁", 2), "🎉🎊");
    }

    #[test]
    fn test_truncate_empty() {
        assert_eq!(truncate_at_char_boundary("", 5), "");
    }

    #[test]
    fn test_truncate_zero() {
        assert_eq!(truncate_at_char_boundary("Hello", 0), "");
    }

    // ── generate_excerpt ─────────────────────────────────────────────

    #[test]
    fn test_excerpt_short_text() {
        let text = "Hello world";
        assert_eq!(generate_excerpt(text, 150), "Hello world");
    }

    #[test]
    fn test_excerpt_long_text() {
        let text = "a".repeat(200);
        let excerpt = generate_excerpt(&text, 150);
        assert!(excerpt.len() <= 154); // 150 + "..."
        assert!(excerpt.ends_with("..."));
    }

    #[test]
    fn test_excerpt_strips_markdown() {
        let text = "# Hello\n**bold** `code` > quote";
        let result = generate_excerpt(text, 150);
        assert!(!result.contains('#'));
        assert!(!result.contains('*'));
        assert!(!result.contains('`'));
        assert!(!result.contains('>'));
    }

    #[test]
    fn test_excerpt_exact_length() {
        let text = "a".repeat(100);
        assert_eq!(generate_excerpt(&text, 100), "a".repeat(100));
    }

    #[test]
    fn test_excerpt_empty() {
        assert_eq!(generate_excerpt("", 150), "");
    }

    #[test]
    fn test_excerpt_break_at_word() {
        let text = "hello world and more words here";
        let excerpt = generate_excerpt(text, 18);
        // Should break at a word boundary, not mid-word
        assert!(excerpt.ends_with("...") || excerpt.len() <= 21);
    }

    #[test]
    fn test_excerpt_chinese_short() {
        // Chinese text shorter than max_chars should be returned as-is
        let text = "中元节到了，你在异乡怎么思念逝去的亲人？";
        assert_eq!(generate_excerpt(text, 150), text);
    }

    #[test]
    fn test_excerpt_chinese_long_truncates() {
        // Chinese text longer than max_chars should truncate at char boundary + "..."
        let text = "中元节到了，你在异乡怎么思念逝去的亲人？晚上十一点，你在出租屋的床上刷到一条朋友圈：老家的路口，有人在烧纸。青烟在微风中徐徐升向夜空。";
        let excerpt = generate_excerpt(text, 20);
        assert!(excerpt.ends_with("..."));
        // Verify char count (excluding "...") is <= max_chars
        let body = &excerpt[..excerpt.len() - 3];
        assert!(body.chars().count() <= 20);
        // Must not panic — the key regression test for the UTF-8 boundary bug
    }

    // ── parse_frontmatter ────────────────────────────────────────────

    #[test]
    fn test_parse_frontmatter_valid() {
        let content = "---\ntitle: My Post\nslug: my-post\ntags:\n  - rust\n  - blog\ndraft: true\n---\n\nContent here";
        let (fm, body) = parse_frontmatter(content);
        assert_eq!(fm.title.unwrap(), "My Post");
        assert_eq!(fm.slug.unwrap(), "my-post");
        assert_eq!(fm.tags.unwrap(), vec!["rust", "blog"]);
        assert_eq!(fm.draft.unwrap(), true);
        assert_eq!(body.trim(), "Content here");
    }

    #[test]
    fn test_parse_frontmatter_no_frontmatter() {
        let content = "Just a regular content without frontmatter";
        let (fm, body) = parse_frontmatter(content);
        assert!(fm.title.is_none());
        assert_eq!(body, "Just a regular content without frontmatter");
    }

    #[test]
    fn test_parse_frontmatter_invalid_yaml() {
        let content = "---\ntitle: *bad_ref\n---\n\nbody";
        let (fm, body) = parse_frontmatter(content);
        // Invalid YAML should fall back to default + full content
        assert!(fm.title.is_none());
        assert!(body.contains("body"));
    }

    #[test]
    fn test_parse_frontmatter_no_closing() {
        let content = "---\ntitle: My Post\n\nThis is the body";
        let (fm, body) = parse_frontmatter(content);
        assert!(fm.title.is_none());
        assert_eq!(body, content.trim());
    }

    #[test]
    fn test_parse_frontmatter_empty() {
        let (fm, body) = parse_frontmatter("");
        assert!(fm.title.is_none());
        assert_eq!(body, "");
    }

    #[test]
    fn test_parse_frontmatter_blank_frontmatter() {
        let content = "---\n---\n\nBody text";
        let (fm, body) = parse_frontmatter(content);
        assert!(fm.title.is_none());
        assert_eq!(body.trim(), "Body text");
    }

    #[test]
    fn test_parse_frontmatter_nested_content_separator() {
        let content = "---\ntitle: My Post\n---\n\nBody with --- in it";
        let (fm, body) = parse_frontmatter(content);
        assert_eq!(fm.title.unwrap(), "My Post");
        assert!(body.contains("---"));
    }

    // ── render_markdown ──────────────────────────────────────────────

    #[test]
    fn test_render_markdown_basic() {
        let html = render_markdown("# Hello\n\nThis is **bold**");
        assert!(html.contains("<h1>"));
        assert!(html.contains("<strong>"));
        assert!(html.contains("Hello"));
    }

    #[test]
    fn test_render_markdown_table() {
        let md = "| A | B |\n|---|---|\n| 1 | 2 |";
        let html = render_markdown(md);
        assert!(html.contains("<table>"));
        assert!(html.contains("<th>"));
    }

    #[test]
    fn test_render_markdown_tasklist() {
        let md = "- [ ] TODO\n- [x] Done";
        let html = render_markdown(md);
        assert!(html.contains("<input") || html.contains("checkbox"));
    }

    #[test]
    fn test_render_markdown_strikethrough() {
        let html = render_markdown("~~strike~~");
        assert!(html.contains("<del>") || html.contains("<s>"));
    }

    #[test]
    fn test_render_markdown_autolink() {
        let html = render_markdown("https://example.com");
        assert!(html.contains("<a href"));
    }

    #[test]
    fn test_render_markdown_footnotes() {
        let md = "Hello[^1]\n\n[^1]: World";
        let html = render_markdown(md);
        assert!(html.contains("footnote") || html.contains("fn-") || html.contains("sup"));
    }

    #[test]
    fn test_render_markdown_code_block() {
        let md = "```rust\nfn main() {}\n```";
        let html = render_markdown(md);
        assert!(html.contains("rust"));
        assert!(html.contains("code") || html.contains("pre"));
    }

    #[test]
    fn test_render_markdown_empty() {
        assert_eq!(render_markdown(""), "");
    }

    // ── TemplateEngine ───────────────────────────────────────────────

    #[test]
    fn test_template_render_simple() {
        let engine = TemplateEngine::new(vec![
            ("hello.html".to_string(), "Hello {{ name }}!".to_string()),
        ]);
        let result = engine.render("hello.html", &serde_json::json!({"name": "World"}));
        assert_eq!(result.unwrap(), "Hello World!");
    }

    #[test]
    fn test_template_not_found() {
        let engine = TemplateEngine::new(vec![]);
        let result = engine.render("nonexistent.html", &serde_json::json!({}));
        assert!(result.is_err());
    }

    #[test]
    fn test_template_render_error() {
        let engine = TemplateEngine::new(vec![
            ("bad.html".to_string(), "Hello {{ bad() }}".to_string()),
        ]);
        // Template that parses but fails at render
        let result = engine.render("bad.html", &serde_json::json!({}));
        assert!(result.is_err());
    }
}
