use std::path::{Path, PathBuf};

use regex::Regex;

/// A reference to an image in markdown content.
///
/// Tracks both the file path and the syntax format so that replacement
/// after upload is precise (no blind-replace ambiguity).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageRef {
    /// Standard markdown: `![alt](path)`
    Standard { path: String },
    /// Obsidian wiki-link: `![[path]]`
    WikiLink { path: String },
}

impl ImageRef {
    /// The file path referenced by this image.
    pub fn path(&self) -> &str {
        match self {
            ImageRef::Standard { path } | ImageRef::WikiLink { path } => path,
        }
    }

    /// Replace this specific reference in `content` with an uploaded file URL.
    ///
    /// Only replaces the exact syntax form that was originally matched,
    /// avoiding accidental replacement of other references to the same path.
    pub fn replace_in(&self, content: &str, file_id: &str) -> String {
        match self {
            ImageRef::Standard { path } => {
                let from = format!("({})", path);
                let to = format!("(/api/files/{})", file_id);
                content.replace(&from, &to)
            }
            ImageRef::WikiLink { path } => {
                let from = format!("![[{}]]", path);
                let to = format!("![](/api/files/{})", file_id);
                content.replace(&from, &to)
            }
        }
    }
}

fn is_local_path(path: &str) -> bool {
    !path.starts_with("http://")
        && !path.starts_with("https://")
        && !path.starts_with("/api/files/")
}

/// Extract image references from markdown content.
///
/// Supports both standard markdown `![alt](path)` and Obsidian wiki-links `![[path]]`.
/// External URLs and already-uploaded `/api/files/` paths are excluded.
pub fn extract_image_refs(content: &str) -> Vec<ImageRef> {
    let mut refs = Vec::new();

    // Standard markdown: ![alt](path)
    let re_standard = Regex::new(r"!\[([^\]]*)\]\(([^)]+)\)").unwrap();
    for cap in re_standard.captures_iter(content) {
        let path = cap[2].to_string();
        if is_local_path(&path) {
            refs.push(ImageRef::Standard { path });
        }
    }

    // Obsidian wiki-links: ![[path]]
    let re_wiki = Regex::new(r"!\[\[([^\]]+)\]\]").unwrap();
    for cap in re_wiki.captures_iter(content) {
        let path = cap[1].to_string();
        if is_local_path(&path) {
            refs.push(ImageRef::WikiLink { path });
        }
    }

    refs
}

/// Resolve image references to actual file paths on disk.
///
/// For each image reference, tries multiple candidate locations:
/// 1. Absolute path or path that already exists
/// 2. Relative to `file_dir` (the markdown file's directory)
/// 3. Inside `assets_dir` (if provided)
///
/// Returns pairs of (ImageRef, resolved PathBuf) for images that were found.
/// Images that cannot be resolved are skipped (caller should log warnings).
pub fn resolve_image_paths(
    refs: &[ImageRef],
    file_dir: &Path,
    assets_dir: Option<&Path>,
) -> Vec<(ImageRef, PathBuf)> {
    let mut resolved = Vec::new();

    for img_ref in refs {
        let img_path_str = img_ref.path();
        let img_path = Path::new(img_path_str);

        let mut candidates: Vec<PathBuf> = Vec::new();

        // Absolute path or already-existing path
        if img_path.is_absolute() || img_path.exists() {
            candidates.push(img_path.to_path_buf());
        }

        // Relative to markdown file's directory
        candidates.push(file_dir.join(img_path_str));

        // Inside assets directory
        if let Some(assets) = assets_dir {
            let in_assets = assets.join(img_path_str);
            if in_assets.exists() {
                candidates.push(in_assets);
            }
        }

        if let Some(found) = candidates.into_iter().find(|p| p.exists()) {
            resolved.push((img_ref.clone(), found));
        }
    }

    resolved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(refs: &[ImageRef]) -> Vec<&str> {
        refs.iter().map(|r| r.path()).collect()
    }

    #[test]
    fn test_extract_basic() {
        let md = "![alt](image.png)";
        let refs = extract_image_refs(md);
        assert_eq!(
            refs,
            vec![ImageRef::Standard {
                path: "image.png".into()
            }]
        );
    }

    #[test]
    fn test_extract_multiple() {
        let md = "![a](a.jpg) and ![b](b.png)";
        assert_eq!(paths(&extract_image_refs(md)), vec!["a.jpg", "b.png"]);
    }

    #[test]
    fn test_extract_external_url() {
        let md = "![alt](https://example.com/img.png)";
        assert!(extract_image_refs(md).is_empty());
    }

    #[test]
    fn test_extract_http_excluded() {
        let md = "![alt](http://example.com/img.png)";
        assert!(extract_image_refs(md).is_empty());
    }

    #[test]
    fn test_extract_api_file() {
        let md = "![alt](/api/files/abc123)";
        assert!(extract_image_refs(md).is_empty());
    }

    #[test]
    fn test_extract_mixed() {
        let md =
            "![local](img.png) and ![web](https://example.com/foo.jpg) and ![api](/api/files/xyz)";
        assert_eq!(paths(&extract_image_refs(md)), vec!["img.png"]);
    }

    #[test]
    fn test_extract_no_images() {
        let md = "Just plain text with no images.";
        assert!(extract_image_refs(md).is_empty());
    }

    #[test]
    fn test_extract_with_spaces() {
        let md = "![alt](my image.png)";
        assert_eq!(paths(&extract_image_refs(md)), vec!["my image.png"]);
    }

    #[test]
    fn test_extract_obsidian_wiki_link() {
        let md = "![[phone-person.png]]";
        let refs = extract_image_refs(md);
        assert_eq!(
            refs,
            vec![ImageRef::WikiLink {
                path: "phone-person.png".into()
            }]
        );
    }

    #[test]
    fn test_extract_obsidian_multiple() {
        let md = "![[a.png]] some text ![[b.jpg]]";
        assert_eq!(paths(&extract_image_refs(md)), vec!["a.png", "b.jpg"]);
    }

    #[test]
    fn test_extract_obsidian_and_standard_mixed() {
        let md = "![standard](img.png) and ![[obsidian.jpg]]";
        let refs = extract_image_refs(md);
        assert_eq!(
            refs,
            vec![
                ImageRef::Standard {
                    path: "img.png".into()
                },
                ImageRef::WikiLink {
                    path: "obsidian.jpg".into()
                },
            ]
        );
    }

    #[test]
    fn test_extract_obsidian_external_excluded() {
        let md = "![[https://example.com/img.png]]";
        assert!(extract_image_refs(md).is_empty());
    }

    // --- replace_in tests ---

    #[test]
    fn test_replace_standard() {
        let r = ImageRef::Standard {
            path: "img.png".into(),
        };
        let content = "![alt](img.png)";
        assert_eq!(r.replace_in(content, "abc123"), "![alt](/api/files/abc123)");
    }

    #[test]
    fn test_replace_wiki_link() {
        let r = ImageRef::WikiLink {
            path: "photo.jpg".into(),
        };
        let content = "![[photo.jpg]]";
        assert_eq!(r.replace_in(content, "xyz789"), "![](/api/files/xyz789)");
    }

    #[test]
    fn test_replace_does_not_cross_formats() {
        // A Standard ref should NOT replace a wiki-link with the same path
        let r = ImageRef::Standard {
            path: "img.png".into(),
        };
        let content = "![[img.png]]";
        assert_eq!(r.replace_in(content, "abc"), "![[img.png]]");

        // A WikiLink ref should NOT replace a standard ref with the same path
        let r = ImageRef::WikiLink {
            path: "img.png".into(),
        };
        let content = "![alt](img.png)";
        assert_eq!(r.replace_in(content, "abc"), "![alt](img.png)");
    }

    // --- resolve_image_paths tests ---

    #[test]
    fn test_resolve_relative_to_file_dir() {
        let temp = tempfile::tempdir().unwrap();
        let file_dir = temp.path();
        let img_path = file_dir.join("img.png");
        std::fs::write(&img_path, b"fake").unwrap();

        let refs = vec![ImageRef::Standard {
            path: "img.png".into(),
        }];
        let resolved = resolve_image_paths(&refs, file_dir, None);

        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].1, img_path);
    }

    #[test]
    fn test_resolve_from_assets_dir() {
        let temp = tempfile::tempdir().unwrap();
        let file_dir = temp.path().join("docs");
        std::fs::create_dir(&file_dir).unwrap();
        let assets_dir = temp.path().join("attachments");
        std::fs::create_dir(&assets_dir).unwrap();
        let img_path = assets_dir.join("photo.jpg");
        std::fs::write(&img_path, b"fake").unwrap();

        let refs = vec![ImageRef::WikiLink {
            path: "photo.jpg".into(),
        }];
        let resolved = resolve_image_paths(&refs, &file_dir, Some(&assets_dir));

        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].1, img_path);
    }

    #[test]
    fn test_resolve_missing_image() {
        let temp = tempfile::tempdir().unwrap();
        let file_dir = temp.path();

        let refs = vec![ImageRef::Standard {
            path: "missing.png".into(),
        }];
        let resolved = resolve_image_paths(&refs, file_dir, None);

        assert!(resolved.is_empty());
    }

    #[test]
    fn test_resolve_multiple_images() {
        let temp = tempfile::tempdir().unwrap();
        let file_dir = temp.path();
        std::fs::write(file_dir.join("a.png"), b"fake").unwrap();
        std::fs::write(file_dir.join("b.jpg"), b"fake").unwrap();

        let refs = vec![
            ImageRef::Standard {
                path: "a.png".into(),
            },
            ImageRef::WikiLink {
                path: "b.jpg".into(),
            },
        ];
        let resolved = resolve_image_paths(&refs, file_dir, None);

        assert_eq!(resolved.len(), 2);
    }
}
