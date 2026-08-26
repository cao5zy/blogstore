use std::path::PathBuf;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CliConfig {
    #[serde(default)]
    pub server: ServerConfig,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ServerConfig {
    /// Full URL of the blogstore server, e.g. "http://localhost:8080"
    #[serde(default = "default_api_url")]
    pub api_url: String,
    /// API key for authentication
    #[serde(default)]
    pub api_key: String,
}

fn default_api_url() -> String {
    "http://localhost:8080".to_string()
}

/// Load CLI config from config files and environment variables.
///
/// Priority: env vars > `./blogstore.toml` > `~/.config/blogstore/config.toml` > defaults
pub fn load() -> Result<CliConfig, anyhow::Error> {
    use config::Config;

    let mut builder = Config::builder()
        .set_default("server.api_url", default_api_url())?
        .set_default("server.api_key", "")?;

    // Load global CLI config
    if let Some(config_dir) = dirs::config_dir() {
        let global_config = config_dir.join("blogstore").join("config.toml");
        if global_config.exists() {
            builder = builder.add_source(config::File::from(global_config).required(false));
        }
    }

    // Load local config (server config, CLI shares the api_key + endpoint)
    let local_config = PathBuf::from("blogstore.toml");
    if local_config.exists() {
        builder = builder.add_source(config::File::from(local_config).required(false));
    }

    // Override from CLI-specific environment variables
    // Use "__" as both prefix_separator and separator so field names with single "_"
    // (e.g. api_url) are preserved. Full env var: BLOGSTORE_CLI__SERVER__API_URL
    builder = builder.add_source(
        config::Environment::with_prefix("BLOGSTORE_CLI")
            .prefix_separator("__")
            .separator("__")
            .try_parsing(true),
    );

    // Also support BLOGSTORE__SERVER__API_URL and BLOGSTORE__SERVER__API_KEY
    builder = builder.add_source(
        config::Environment::with_prefix("BLOGSTORE")
            .prefix_separator("__")
            .separator("__")
            .try_parsing(true),
    );

    let cfg: CliConfig = builder.build()?.try_deserialize()?;
    Ok(cfg)
}
