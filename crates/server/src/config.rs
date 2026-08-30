use dumbo_config::{load_config_with_param, EnvConfig, LoadingParam};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub database: DatabaseConfig,
    #[serde(default)]
    pub site: SiteConfig,
    #[serde(default)]
    pub minio: MinioConfig,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub cache: CacheConfig,
    #[serde(default)]
    pub static_sites: StaticSitesConfig,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServerConfig {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub base_url: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_port(),
            base_url: String::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DatabaseConfig {
    #[serde(default = "default_db_path")]
    pub path: String,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            path: default_db_path(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SiteConfig {
    #[serde(default = "default_site_name")]
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Optional public origin (e.g. `https://example.com`). When set, feed and
    /// sitemap emit absolute URLs. Empty string is treated as unset.
    #[serde(default)]
    pub public_url: Option<String>,
}

impl Default for SiteConfig {
    fn default() -> Self {
        Self {
            name: default_site_name(),
            description: String::default(),
            public_url: None,
        }
    }
}

impl SiteConfig {
    /// Normalize `public_url`: trim trailing slashes and treat empty as unset.
    pub fn normalize_public_url(&mut self) {
        self.public_url = self
            .public_url
            .as_deref()
            .map(|url| url.trim_end_matches('/').to_string())
            .filter(|url| !url.is_empty());
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MinioConfig {
    pub endpoint: Option<String>,
    pub bucket: Option<String>,
    pub access_key: Option<String>,
    pub secret_key: Option<String>,
    #[serde(default = "default_region")]
    pub region: String,
}

impl Default for MinioConfig {
    fn default() -> Self {
        Self {
            endpoint: None,
            bucket: None,
            access_key: None,
            secret_key: None,
            region: default_region(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AuthConfig {
    pub api_key: Option<String>,
    #[serde(default)]
    pub public_list: bool,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            api_key: None,
            public_list: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CacheConfig {
    #[serde(default = "default_cache_max")]
    pub max_capacity: u64,
    #[serde(default = "default_cache_ttl")]
    pub ttl_seconds: u64,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            max_capacity: default_cache_max(),
            ttl_seconds: default_cache_ttl(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StaticSitesConfig {
    #[serde(default = "default_static_sites_prefix")]
    pub prefix: String,
    #[serde(default = "default_static_sites_retention")]
    pub default_retention_days: f64,
    #[serde(default = "default_static_sites_max_size")]
    pub max_total_size_mb: u64,
    #[serde(default = "default_static_sites_max_files")]
    pub max_files: usize,
}

impl Default for StaticSitesConfig {
    fn default() -> Self {
        Self {
            prefix: default_static_sites_prefix(),
            default_retention_days: default_static_sites_retention(),
            max_total_size_mb: default_static_sites_max_size(),
            max_files: default_static_sites_max_files(),
        }
    }
}

// ── Defaults ───────────────────────────────────────────────────

fn default_host() -> String {
    "0.0.0.0".to_string()
}
fn default_port() -> u16 {
    8080
}
fn default_db_path() -> String {
    "data/blogstore.db".to_string()
}
fn default_site_name() -> String {
    "My Blog".to_string()
}
fn default_region() -> String {
    "us-east-1".to_string()
}
fn default_cache_max() -> u64 {
    200
}
fn default_cache_ttl() -> u64 {
    3600
}
fn default_static_sites_prefix() -> String {
    "__static__files".to_string()
}
fn default_static_sites_retention() -> f64 {
    7.0
}
fn default_static_sites_max_size() -> u64 {
    200
}
fn default_static_sites_max_files() -> usize {
    1000
}

impl Config {
    /// Load from TOML file (blogstore.toml) and overlay environment variables.
    ///
    /// In development, reads from `blogstore.toml` in the working directory.
    /// In deployment, configure via `BLOGSTORE_*` environment variables.
    /// Env vars take precedence over file values. Missing fields fall back
    /// to serde defaults.
    pub fn load() -> Self {
        let config_file = Path::new("blogstore.toml");
        let param = LoadingParam {
            file: if config_file.exists() {
                Some(config_file)
            } else {
                None
            },
            env_prefix: Some(EnvConfig::new("BLOGSTORE".to_string(), None)),
        };
        load_config_with_param(&param).unwrap_or_default()
    }

    /// Validate configuration values and return a list of human-readable errors.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let prefix = &self.static_sites.prefix;

        if prefix.is_empty() {
            errors.push(r#"static_sites.prefix = "": must be non-empty"#.to_string());
        } else if prefix.contains('/') {
            errors.push(format!(
                r#"static_sites.prefix = "{prefix}": must be a single path segment (no '/')"#
            ));
        }

        const RESERVED: &[&str] = &[
            "posts",
            "tags",
            "archive",
            "api",
            "static",
            "atom.xml",
            "feed.xml",
            "sitemap.xml",
        ];
        if RESERVED.contains(&prefix.as_str()) {
            errors.push(format!(
                r#"static_sites.prefix = "{prefix}": collides with reserved route /{prefix}"#
            ));
        }

        let retention = self.static_sites.default_retention_days;
        if !retention.is_finite() || !(retention >= 1.0 / 1440.0 && retention <= 365.0) {
            errors.push(format!(
                "static_sites.default_retention_days = {retention}: must be a finite number between 1 minute and 365 days"
            ));
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_public_url_missing_defaults_to_none() {
        let config = Config::default();
        assert!(config.site.public_url.is_none());
    }

    #[test]
    fn test_public_url_empty_string_treated_as_unset() {
        let mut config = Config::default();
        config.site.public_url = Some("".to_string());
        config.site.normalize_public_url();
        assert!(config.site.public_url.is_none());
    }

    #[test]
    fn test_public_url_trims_trailing_slash() {
        let mut config = Config::default();
        config.site.public_url = Some("https://example.com/".to_string());
        config.site.normalize_public_url();
        assert_eq!(config.site.public_url, Some("https://example.com".to_string()));
    }

    #[test]
    fn test_static_prefix_reserved_for_feed_and_sitemap() {
        let mut config = Config::default();
        for reserved in ["atom.xml", "feed.xml", "sitemap.xml"] {
            config.static_sites.prefix = reserved.to_string();
            let errors = config.validate().unwrap_err();
            let msg = errors.join(", ");
            assert!(msg.contains(reserved));
            assert!(msg.contains("reserved route"));
        }
    }
}
