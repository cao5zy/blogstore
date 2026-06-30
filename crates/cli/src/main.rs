use std::path::PathBuf;

use clap::{Parser, Subcommand};

use blogstore_cli::client;
use blogstore_cli::config;

#[derive(Parser)]
#[command(name = "blogstore", about = "BlogStore CLI — manage your blog from the terminal")]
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
    Publish {
        slug: String,
    },
    /// Unpublish a published post (revert to draft)
    Unpublish {
        slug: String,
    },
    /// Delete a post
    Delete {
        slug: String,
    },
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
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn".into()),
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
    let markdown_body = if body.is_empty() { content.clone() } else { body };

    // Find referenced image paths
    let image_paths = extract_image_paths(&markdown_body);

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
    let file_dir = std::path::Path::new(file_path).parent().unwrap_or(std::path::Path::new("."));
    let mut resolved_images: Vec<(String, PathBuf)> = Vec::new();

    for img_path_str in &image_paths {
        let img_path = std::path::Path::new(img_path_str);
        // Try different resolutions
        let mut candidates: Vec<PathBuf> = Vec::new();
        if img_path.is_absolute() || img_path.exists() {
            candidates.push(img_path.to_path_buf());
        }
        candidates.push(file_dir.join(img_path_str));
        if let Some(ref assets) = assets_base {
            let in_assets = std::path::Path::new(assets).join(img_path_str);
            if in_assets.exists() {
                candidates.push(in_assets);
            }
        }

        let found = candidates.into_iter().find(|p| p.exists());
        match found {
            Some(path) => {
                resolved_images.push((img_path_str.clone(), path));
            }
            None => {
                eprintln!("Warning: Image not found: {}", img_path_str);
            }
        }
    }

    // Upload images and collect file_ids
    let mut file_ids: Vec<String> = Vec::new();
    let mut path_to_file_id: std::collections::HashMap<String, String> = std::collections::HashMap::new();

    for (original_path, full_path) in &resolved_images {
        let data = tokio::fs::read(full_path).await?;
        let filename = full_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();

        let resp = api.upload_file(&filename, &data).await?;
        path_to_file_id.insert(original_path.clone(), resp.id.clone());
        file_ids.push(resp.id);
        eprintln!("  Uploaded image: {} → {}", filename, resp.url);
    }

    // Replace image paths in content
    let mut final_content = markdown_body.clone();
    for (original_path, file_id) in &path_to_file_id {
        // Replace ![](original_path) with ![](/api/files/{file_id})
        let search = format!("({})", original_path);
        let replacement = format!("(/api/files/{})", file_id);
        final_content = final_content.replace(&search, &replacement);
    }

    // Upload the post
    let fm_title = fm.title.clone();
    let fm_excerpt = fm.excerpt.clone();
    let fm_tags = fm.tags.clone();

    let slug = if update {
        let slug = fm.slug.or_else(|| {
            fm.aliases.and_then(|a| a.into_iter().next())
        }).unwrap_or_else(|| blogstore_core::rendering::slugify(&fm_title.clone().unwrap_or_default()));

        api.update_post(
            &slug,
            &final_content,
            fm_title.as_deref(),
            fm_excerpt.as_deref(),
            None,
        )
        .await?;
        eprintln!("Updated post: {}", slug);
        slug
    } else {
        let slug_value = fm.slug.or_else(|| {
            fm.aliases.and_then(|a| a.into_iter().next())
        }).unwrap_or_else(|| blogstore_core::rendering::slugify(&fm_title.clone().unwrap_or_default()));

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

    // ── extract_image_paths ─────────────────────────────────────

    #[test]
    fn test_extract_image_paths_basic() {
        let md = "![alt](image.png)";
        let paths = extract_image_paths(md);
        assert_eq!(paths, vec!["image.png"]);
    }

    #[test]
    fn test_extract_image_paths_multiple() {
        let md = "![a](a.jpg) and ![b](b.png)";
        let paths = extract_image_paths(md);
        assert_eq!(paths, vec!["a.jpg", "b.png"]);
    }

    #[test]
    fn test_extract_image_paths_external_url() {
        let md = "![alt](https://example.com/img.png)";
        let paths = extract_image_paths(md);
        assert!(paths.is_empty());
    }

    #[test]
    fn test_extract_image_paths_api_file() {
        let md = "![alt](/api/files/abc123)";
        let paths = extract_image_paths(md);
        assert!(paths.is_empty());
    }

    #[test]
    fn test_extract_image_paths_mixed() {
        let md = "![local](img.png) and ![web](https://example.com/foo.jpg) and ![api](/api/files/xyz)";
        let paths = extract_image_paths(md);
        assert_eq!(paths, vec!["img.png"]);
    }

    #[test]
    fn test_extract_image_paths_no_images() {
        let md = "Just plain text with no images.";
        let paths = extract_image_paths(md);
        assert!(paths.is_empty());
    }

    #[test]
    fn test_extract_image_paths_with_spaces() {
        let md = "![alt](my image.png)";
        let paths = extract_image_paths(md);
        assert_eq!(paths, vec!["my image.png"]);
    }

    #[test]
    fn test_extract_image_paths_http_excluded() {
        let md = "![alt](http://example.com/img.png)";
        let paths = extract_image_paths(md);
        assert!(paths.is_empty());
    }

    // ── Command Parsing ─────────────────────────────────────────

    #[test]
    fn test_parse_upload_command() {
        let cli = Cli::try_parse_from(&["blogstore", "upload", "post.md"]).unwrap();
        match cli.command {
            Commands::Upload { file, publish, update, assets_dir } => {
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
            "blogstore", "upload", "post.md",
            "--publish", "--update",
            "--assets-dir", "images",
        ]).unwrap();
        match cli.command {
            Commands::Upload { file, publish, update, assets_dir } => {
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
}

/// Extract image reference paths from markdown content.
fn extract_image_paths(content: &str) -> Vec<String> {
    let re = regex::Regex::new(r"!\[([^\]]*)\]\(([^)]+)\)").unwrap();
    re.captures_iter(content)
        .map(|cap| cap[2].to_string())
        .filter(|path| {
            // Filter out external URLs and already-processed paths
            !path.starts_with("http://")
                && !path.starts_with("https://")
                && !path.starts_with("/api/files/")
        })
        .collect()
}
