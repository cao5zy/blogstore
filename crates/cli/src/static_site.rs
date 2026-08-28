use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// Check whether a path looks like a zip archive by extension.
pub fn is_zip_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("zip"))
        .unwrap_or(false)
}

/// Prepare a static-site archive from a local directory or an existing zip file.
///
/// - If `path` is a file ending in `.zip`/`.ZIP`, returns its contents as-is.
/// - If `path` is a directory, recursively zips all regular files (dotfiles
///   included) into a new zip archive and returns the bytes.
/// - Symlinks are skipped with a warning printed to stderr.
/// - Anything else produces a clear error.
pub fn prepare_site_archive(path: &Path) -> Result<Vec<u8>, anyhow::Error> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| anyhow::anyhow!("Failed to read {}: {}", path.display(), e))?;

    if meta.file_type().is_symlink() {
        anyhow::bail!("Path is a symlink: {}", path.display());
    }

    if path.is_file() {
        if is_zip_path(path) {
            std::fs::read(path)
                .map_err(|e| anyhow::anyhow!("Failed to read zip file {}: {}", path.display(), e))
        } else {
            anyhow::bail!("Path is not a .zip file: {}", path.display());
        }
    } else if path.is_dir() {
        zip_directory(path)
    } else {
        anyhow::bail!("Path is not a file or directory: {}", path.display());
    }
}

fn zip_directory(dir: &Path) -> Result<Vec<u8>, anyhow::Error> {
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    collect_files(dir, dir, &mut files)?;

    let mut buf = Vec::new();
    {
        let mut writer = ZipWriter::new(Cursor::new(&mut buf));
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        for (full_path, rel_path) in files {
            let data = std::fs::read(&full_path)
                .map_err(|e| anyhow::anyhow!("Failed to read {}: {}", full_path.display(), e))?;
            writer.start_file(&rel_path, options)?;
            writer.write_all(&data)?;
        }

        writer.finish()?;
    }

    Ok(buf)
}

fn collect_files(
    base: &Path,
    current: &Path,
    out: &mut Vec<(PathBuf, String)>,
) -> Result<(), anyhow::Error> {
    let entries = std::fs::read_dir(current)
        .map_err(|e| anyhow::anyhow!("Failed to read directory {}: {}", current.display(), e))?;

    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        let rel = path
            .strip_prefix(base)
            .map_err(|_| {
                anyhow::anyhow!(
                    "Path {} is not under base {}",
                    path.display(),
                    base.display()
                )
            })?
            .to_string_lossy()
            .replace('\\', "/");

        if file_type.is_symlink() {
            eprintln!("Warning: Skipping symlink: {}", rel);
            continue;
        }

        if file_type.is_dir() {
            collect_files(base, &path, out)?;
        } else if file_type.is_file() {
            out.push((path, rel));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn test_is_zip_path() {
        assert!(is_zip_path(Path::new("site.zip")));
        assert!(is_zip_path(Path::new("site.ZIP")));
        assert!(!is_zip_path(Path::new("site.tar")));
        assert!(!is_zip_path(Path::new("site")));
    }

    #[test]
    fn test_zip_directory_includes_files_skips_symlinks() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();

        std::fs::write(base.join("index.html"), b"<h1>Hello</h1>").unwrap();
        let css_dir = base.join("css");
        std::fs::create_dir(&css_dir).unwrap();
        std::fs::write(css_dir.join("style.css"), b"body {}").unwrap();
        std::fs::write(base.join(".dotfile"), b"secret").unwrap();

        let real = base.join("real.txt");
        std::fs::write(&real, b"real").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, base.join("link.txt")).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&real, base.join("link.txt")).unwrap();

        let zip_bytes = prepare_site_archive(base).unwrap();
        let reader = Cursor::new(zip_bytes);
        let mut archive = zip::ZipArchive::new(reader).unwrap();

        let mut names: Vec<String> = Vec::new();
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).unwrap();
            let mut contents = Vec::new();
            file.read_to_end(&mut contents).unwrap();
            names.push(file.name().to_string());

            match file.name() {
                "index.html" => assert_eq!(contents, b"<h1>Hello</h1>"),
                "css/style.css" => assert_eq!(contents, b"body {}"),
                ".dotfile" => assert_eq!(contents, b"secret"),
                "real.txt" => assert_eq!(contents, b"real"),
                other => panic!("Unexpected archive entry: {}", other),
            }
        }

        assert!(names.contains(&"index.html".to_string()));
        assert!(names.contains(&"css/style.css".to_string()));
        assert!(names.contains(&".dotfile".to_string()));
        assert!(names.contains(&"real.txt".to_string()));
        assert!(!names.contains(&"link.txt".to_string()));
        assert_eq!(names.len(), 4);
    }

    #[test]
    fn test_zip_empty_directory() {
        let temp = tempfile::tempdir().unwrap();
        let zip_bytes = prepare_site_archive(temp.path()).unwrap();
        let reader = Cursor::new(zip_bytes);
        let archive = zip::ZipArchive::new(reader).unwrap();
        assert_eq!(archive.len(), 0);
    }

    #[test]
    fn test_prepare_site_archive_nonexistent_path() {
        let result = prepare_site_archive(Path::new("/definitely/does/not/exist"));
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(msg.contains("Failed to read"));
    }

    #[test]
    fn test_prepare_site_archive_non_zip_file() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("site.tar");
        std::fs::write(&file, b"not a zip").unwrap();

        let result = prepare_site_archive(&file);
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(msg.contains("not a .zip file"));
    }

    #[test]
    fn test_prepare_site_archive_existing_zip() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("src");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"a").unwrap();

        let zip_path = temp.path().join("site.zip");
        let bytes = zip_directory(&dir).unwrap();
        std::fs::write(&zip_path, &bytes).unwrap();

        let loaded = prepare_site_archive(&zip_path).unwrap();
        assert_eq!(loaded, bytes);

        let reader = Cursor::new(loaded);
        let mut archive = zip::ZipArchive::new(reader).unwrap();
        assert_eq!(archive.len(), 1);
        assert_eq!(archive.by_index(0).unwrap().name(), "a.txt");
    }
}
