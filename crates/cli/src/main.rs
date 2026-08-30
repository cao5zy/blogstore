use clap::{Parser, Subcommand};

use blogstore_cli::client;
use blogstore_cli::config;
use blogstore_cli::markdown;
use blogstore_cli::static_site;

#[derive(Parser)]
#[command(
    name = "blogstore",
    about = "BlogStore CLI — manage your blog from the terminal"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Upload a single Obsidian markdown file
    Upload {
        /// Path to the .md file
        file: String,
        /// Publish immediately instead of saving as draft
        #[arg(long)]
        publish: bool,
        /// Update an existing post (match by slug)
        #[arg(long)]
        update: bool,
        /// Directory containing referenced images (auto-detected otherwise)
        #[arg(long)]
        assets_dir: Option<String>,
    },
    /// Publish a draft post
    Publish { slug: String },
    /// Unpublish a published post (revert to draft)
    Unpublish { slug: String },
    /// Delete a post
    Delete { slug: String },
    /// List posts
    List {
        /// Filter by status: "published" or "draft"
        #[arg(long)]
        status: Option<String>,
    },
    /// Show a single post's details
    Show {
        slug: String,
        /// Show the raw Markdown content
        #[arg(long)]
        content: bool,
    },
    /// Generate a default blogstore.toml in the current directory
    Init,
    /// Show current configuration
    Config,
    /// Upload a static site directory or zip archive
    UploadSite {
        /// Path to a directory or .zip file
        path: String,
        /// Entry filename (e.g. index.html)
        #[arg(long)]
        entry: Option<String>,
        /// Number of days until the site expires (fractional days supported, e.g. 0.5 = 12 hours)
        #[arg(long)]
        retention_days: Option<f64>,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Upload {
            file,
            publish,
            update,
            assets_dir,
        } => cmd_upload(&file, publish, update, assets_dir).await?,
        Commands::Publish { slug } => cmd_publish(&slug).await?,
        Commands::Unpublish { slug } => cmd_unpublish(&slug).await?,
        Commands::Delete { slug } => cmd_delete(&slug).await?,
        Commands::List { status } => cmd_list(status.as_deref()).await?,
        Commands::Show { slug, content } => cmd_show(&slug, content).await?,
        Commands::Init => cmd_init()?,
        Commands::Config => cmd_config()?,
        Commands::UploadSite {
            path,
            entry,
            retention_days,
        } => cmd_upload_site(&path, entry.as_deref(), retention_days).await?,
    }

    Ok(())
}

// ── Command Implementations ────────────────────────────────────

/// Upload an Obsidian markdown file.
async fn cmd_upload(
    file_path: &str,
    publish: bool,
    update: bool,
    assets_dir: Option<String>,
) -> anyhow::Result<()> {
    let cfg = config::load()?;
    let api = client::BlogstoreClient::new(&cfg.server.api_url, &cfg.server.api_key)?;

    // Read the markdown file
    let content = tokio::fs::read_to_string(file_path)
        .await
        .map_err(|e| anyhow::anyhow!("Failed to read {}: {}", file_path, e))?;

    // Parse frontmatter
    let (fm, body) = blogstore_core::rendering::parse_frontmatter(&content);

    // Determine if the frontmatter explicitly marks as draft
    let is_draft = fm.draft.unwrap_or(false);
    let effective_draft = !publish && is_draft;

    // Build the markdown content (without frontmatter)
    let markdown_body = if body.is_empty() {
        content.clone()
    } else {
        body
    };

    // Find referenced images (standard markdown + Obsidian wiki-links)
    let image_refs = markdown::extract_image_refs(&markdown_body);

    // Determine assets directory
    let assets_base = assets_dir.or_else(|| {
        // Try common Obsidian attachment directories relative to the markdown file
        let base = std::path::Path::new(file_path).parent()?;
        for dir_name in &["attachments", "_resources", "assets"] {
            let path = base.join(dir_name);
            if path.is_dir() {
                return Some(path.to_string_lossy().to_string());
            }
        }
        None
    });

    // Resolve image paths to actual files
    let file_dir = std::path::Path::new(file_path)
        .parent()
        .unwrap_or(std::path::Path::new("."));
    let resolved_images = markdown::resolve_image_paths(
        &image_refs,
        file_dir,
        assets_base.as_deref().map(std::path::Path::new),
    );

    // Warn about unresolved images
    let resolved_paths: std::collections::HashSet<_> = resolved_images
        .iter()
        .map(|(r, _)| r.path().to_string())
        .collect();
    for img_ref in &image_refs {
        if !resolved_paths.contains(img_ref.path()) {
            eprintln!("Warning: Image not found: {}", img_ref.path());
        }
    }

    // Upload images and collect file_ids
    let mut file_ids: Vec<String> = Vec::new();
    let mut uploaded_refs: Vec<(markdown::ImageRef, String)> = Vec::new();

    for (img_ref, full_path) in &resolved_images {
        let data = tokio::fs::read(full_path).await?;
        let filename = full_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();

        let resp = api.upload_file(&filename, &data).await?;
        uploaded_refs.push((img_ref.clone(), resp.id.clone()));
        file_ids.push(resp.id);
        eprintln!("  Uploaded image: {} → {}", filename, resp.url);
    }

    // Replace image references in content (precise: each ref knows its own syntax)
    let mut final_content = markdown_body.clone();
    for (img_ref, file_id) in &uploaded_refs {
        final_content = img_ref.replace_in(&final_content, file_id);
    }

    // Upload the post
    let fm_title = fm.title.clone();
    let fm_excerpt = fm.excerpt.clone();
    let fm_tags = fm.tags.clone();

    let slug = if update {
        let slug = fm
            .slug
            .or_else(|| fm.aliases.and_then(|a| a.into_iter().next()))
            .unwrap_or_else(|| {
                blogstore_core::rendering::slugify(&fm_title.clone().unwrap_or_default())
            });

        let tags: Vec<String> = fm_tags.unwrap_or_default();

        api.update_post(
            &slug,
            &final_content,
            fm_title.as_deref(),
            fm_excerpt.as_deref(),
            Some(&tags),
            Some(effective_draft),
            &file_ids,
        )
        .await?;
        eprintln!("Updated post: {}", slug);
        slug
    } else {
        let slug_value = fm
            .slug
            .or_else(|| fm.aliases.and_then(|a| a.into_iter().next()))
            .unwrap_or_else(|| {
                blogstore_core::rendering::slugify(&fm_title.clone().unwrap_or_default())
            });

        let tags: Vec<String> = fm_tags.unwrap_or_default();

        let resp = api
            .create_post(
                fm_title.as_deref(),
                Some(&slug_value),
                &final_content,
                fm_excerpt.as_deref(),
                &tags,
                effective_draft,
                &file_ids,
            )
            .await?;
        eprintln!("Created post: {} (status: {})", resp.slug, resp.status);
        resp.slug
    };

    println!("{}", slug);
    Ok(())
}

async fn cmd_publish(slug: &str) -> anyhow::Result<()> {
    let cfg = config::load()?;
    let api = client::BlogstoreClient::new(&cfg.server.api_url, &cfg.server.api_key)?;
    api.publish_post(slug, true).await?;
    println!("Published: {}", slug);
    Ok(())
}

async fn cmd_unpublish(slug: &str) -> anyhow::Result<()> {
    let cfg = config::load()?;
    let api = client::BlogstoreClient::new(&cfg.server.api_url, &cfg.server.api_key)?;
    api.publish_post(slug, false).await?;
    println!("Unpublished: {}", slug);
    Ok(())
}

async fn cmd_delete(slug: &str) -> anyhow::Result<()> {
    let cfg = config::load()?;
    let api = client::BlogstoreClient::new(&cfg.server.api_url, &cfg.server.api_key)?;
    api.delete_post(slug).await?;
    println!("Deleted: {}", slug);
    Ok(())
}

async fn cmd_list(status: Option<&str>) -> anyhow::Result<()> {
    let cfg = config::load()?;
    let api = client::BlogstoreClient::new(&cfg.server.api_url, &cfg.server.api_key)?;
    let resp = api.list_posts(status.unwrap_or("published")).await?;

    if resp.items.is_empty() {
        println!("No posts found.");
        return Ok(());
    }

    println!("{:<4} {:<40} {:<12} {:<20}", "#", "Title", "Status", "Date");
    println!("{}", "-".repeat(80));
    for (i, post) in resp.items.iter().enumerate() {
        // Truncate title for display
        let title = if post.title.len() > 38 {
            format!("{}...", &post.title[..35])
        } else {
            post.title.clone()
        };
        println!(
            "{:<4} {:<40} {:<12} {:<20}",
            i + 1,
            title,
            "", // status not available in PostSummary
            post.created_at
        );
    }
    Ok(())
}

async fn cmd_show(slug: &str, show_content: bool) -> anyhow::Result<()> {
    let cfg = config::load()?;
    let api = client::BlogstoreClient::new(&cfg.server.api_url, &cfg.server.api_key)?;
    let post = api.get_post(slug).await?;

    println!("Title: {}", post.title);
    println!("Slug: {}", post.slug);
    println!("Status: {}", post.status);
    println!("Tags: {}", post.tags.join(", "));
    println!("Created: {}", post.created_at);

    if show_content {
        println!("---");
        println!("{}", post.raw_content);
    }

    Ok(())
}

fn cmd_init() -> anyhow::Result<()> {
    let path = std::env::current_dir()?.join("blogstore.toml");
    if path.exists() {
        anyhow::bail!("blogstore.toml already exists");
    }
    let default_config = r#"# BlogStore Server Configuration

[server]
host = "0.0.0.0"
port = 8080
base_url = ""

[database]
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
api_key = "change-me-to-a-secret-key"

[cache]
max_capacity = 200
ttl_seconds = 3600
"#;
    std::fs::write(&path, default_config)?;
    println!("Created: {}", path.display());
    Ok(())
}

fn cmd_config() -> anyhow::Result<()> {
    match config::load() {
        Ok(cfg) => {
            println!("Server URL: {}", cfg.server.api_url);
            println!("Server API Key: {}", mask_key(&cfg.server.api_key));
        }
        Err(e) => {
            eprintln!("Configuration error: {}", e);
        }
    }
    Ok(())
}

async fn cmd_upload_site(
    path: &str,
    entry: Option<&str>,
    retention_days: Option<f64>,
) -> anyhow::Result<()> {
    let cfg = config::load()?;
    let api = client::BlogstoreClient::new(&cfg.server.api_url, &cfg.server.api_key)?;

    let archive_path = std::path::Path::new(path);
    let data = static_site::prepare_site_archive(archive_path)?;

    let resp = api.upload_static_site(&data, entry, retention_days).await?;
    let absolute_url = blogstore_cli::absolute_site_url(&cfg.server.api_url, &resp.url);

    println!("Static site uploaded: {}", absolute_url);
    println!("ID: {}", resp.id);
    println!("Entry: {}", resp.entry);
    println!("Expires: {}", resp.expires_at);

    Ok(())
}

fn mask_key(key: &str) -> String {
    if key.len() <= 8 {
        return "***".to_string();
    }
    format!("{}***", &key[..4])
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── mask_key ────────────────────────────────────────────────

    #[test]
    fn test_mask_key_short() {
        assert_eq!(mask_key("short"), "***");
    }

    #[test]
    fn test_mask_key_exact_eight() {
        assert_eq!(mask_key("12345678"), "***");
    }

    #[test]
    fn test_mask_key_long() {
        assert_eq!(mask_key("abcdefghij"), "abcd***");
    }

    #[test]
    fn test_mask_key_empty() {
        assert_eq!(mask_key(""), "***");
    }

    // ── Command Parsing ─────────────────────────────────────────

    #[test]
    fn test_parse_upload_command() {
        let cli = Cli::try_parse_from(&["blogstore", "upload", "post.md"]).unwrap();
        match cli.command {
            Commands::Upload {
                file,
                publish,
                update,
                assets_dir,
            } => {
                assert_eq!(file, "post.md");
                assert!(!publish);
                assert!(!update);
                assert!(assets_dir.is_none());
            }
            _ => panic!("Expected Upload command"),
        }
    }

    #[test]
    fn test_parse_upload_with_flags() {
        let cli = Cli::try_parse_from(&[
            "blogstore",
            "upload",
            "post.md",
            "--publish",
            "--update",
            "--assets-dir",
            "images",
        ])
        .unwrap();
        match cli.command {
            Commands::Upload {
                file,
                publish,
                update,
                assets_dir,
            } => {
                assert_eq!(file, "post.md");
                assert!(publish);
                assert!(update);
                assert_eq!(assets_dir.unwrap(), "images");
            }
            _ => panic!("Expected Upload command"),
        }
    }

    #[test]
    fn test_parse_publish_command() {
        let cli = Cli::try_parse_from(&["blogstore", "publish", "my-post"]).unwrap();
        match cli.command {
            Commands::Publish { slug } => assert_eq!(slug, "my-post"),
            _ => panic!("Expected Publish command"),
        }
    }

    #[test]
    fn test_parse_unpublish_command() {
        let cli = Cli::try_parse_from(&["blogstore", "unpublish", "my-post"]).unwrap();
        match cli.command {
            Commands::Unpublish { slug } => assert_eq!(slug, "my-post"),
            _ => panic!("Expected Unpublish command"),
        }
    }

    #[test]
    fn test_parse_delete_command() {
        let cli = Cli::try_parse_from(&["blogstore", "delete", "my-post"]).unwrap();
        match cli.command {
            Commands::Delete { slug } => assert_eq!(slug, "my-post"),
            _ => panic!("Expected Delete command"),
        }
    }

    #[test]
    fn test_parse_list_command() {
        let cli = Cli::try_parse_from(&["blogstore", "list"]).unwrap();
        match cli.command {
            Commands::List { status } => assert!(status.is_none()),
            _ => panic!("Expected List command"),
        }
    }

    #[test]
    fn test_parse_list_with_status() {
        let cli = Cli::try_parse_from(&["blogstore", "list", "--status", "published"]).unwrap();
        match cli.command {
            Commands::List { status } => assert_eq!(status.unwrap(), "published"),
            _ => panic!("Expected List command"),
        }
    }

    #[test]
    fn test_parse_show_command() {
        let cli = Cli::try_parse_from(&["blogstore", "show", "my-post"]).unwrap();
        match cli.command {
            Commands::Show { slug, content } => {
                assert_eq!(slug, "my-post");
                assert!(!content);
            }
            _ => panic!("Expected Show command"),
        }
    }

    #[test]
    fn test_parse_show_with_content() {
        let cli = Cli::try_parse_from(&["blogstore", "show", "my-post", "--content"]).unwrap();
        match cli.command {
            Commands::Show { slug, content } => {
                assert_eq!(slug, "my-post");
                assert!(content);
            }
            _ => panic!("Expected Show command"),
        }
    }

    #[test]
    fn test_parse_init_command() {
        let cli = Cli::try_parse_from(&["blogstore", "init"]).unwrap();
        match cli.command {
            Commands::Init => {}
            _ => panic!("Expected Init command"),
        }
    }

    #[test]
    fn test_parse_config_command() {
        let cli = Cli::try_parse_from(&["blogstore", "config"]).unwrap();
        match cli.command {
            Commands::Config => {}
            _ => panic!("Expected Config command"),
        }
    }

    #[test]
    fn test_parse_invalid_command() {
        let result = Cli::try_parse_from(&["blogstore", "unknown"]);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_upload_site_command() {
        let cli = Cli::try_parse_from(&["blogstore", "upload-site", "./dist"]).unwrap();
        match cli.command {
            Commands::UploadSite {
                path,
                entry,
                retention_days,
            } => {
                assert_eq!(path, "./dist");
                assert!(entry.is_none());
                assert!(retention_days.is_none());
            }
            _ => panic!("Expected UploadSite command"),
        }
    }

    #[test]
    fn test_parse_upload_site_with_options() {
        let cli = Cli::try_parse_from(&[
            "blogstore",
            "upload-site",
            "./dist",
            "--entry",
            "index.html",
            "--retention-days",
            "7",
        ])
        .unwrap();
        match cli.command {
            Commands::UploadSite {
                path,
                entry,
                retention_days,
            } => {
                assert_eq!(path, "./dist");
                assert_eq!(entry.unwrap(), "index.html");
                assert_eq!(retention_days.unwrap(), 7.0);
            }
            _ => panic!("Expected UploadSite command"),
        }
    }

    #[test]
    fn test_absolute_site_url_without_base_url_prefix() {
        assert_eq!(
            blogstore_cli::absolute_site_url("http://localhost:8080", "/sites/s1/index.html"),
            "http://localhost:8080/sites/s1/index.html"
        );
    }

    #[test]
    fn test_absolute_site_url_with_trailing_slash() {
        assert_eq!(
            blogstore_cli::absolute_site_url("http://localhost:8080/", "/sites/s1/index.html"),
            "http://localhost:8080/sites/s1/index.html"
        );
    }

    #[test]
    fn test_absolute_site_url_with_base_url_in_response() {
        assert_eq!(
            blogstore_cli::absolute_site_url("http://localhost:8080", "/blog/sites/s1/index.html"),
            "http://localhost:8080/blog/sites/s1/index.html"
        );
    }

    #[test]
    fn test_absolute_site_url_no_double_prefix() {
        assert_eq!(
            blogstore_cli::absolute_site_url(
                "http://localhost:8080/blog-store",
                "/blog-store/__static__files/s1/index.html"
            ),
            "http://localhost:8080/blog-store/__static__files/s1/index.html"
        );
    }
}
