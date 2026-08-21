use dumbo_config::{EnvConfig, LoadingParam, load_config_with_param};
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
}

impl Default for SiteConfig {
    fn default() -> Self {
        Self {
            name: default_site_name(),
            description: String::default(),
        }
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
        Self { api_key: None, public_list: false }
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
            file: if config_file.exists() { Some(config_file) } else { None },
            env_prefix: Some(EnvConfig::new("BLOGSTORE".to_string(), None)),
        };
        load_config_with_param(&param).unwrap_or_default()
    }
}
