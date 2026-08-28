pub mod client;
pub mod config;
pub mod markdown;
pub mod static_site;

/// Combine the configured server base URL with the relative URL returned by the API.
///
/// Only the origin of the configured server URL is used; the returned URL is used
/// as-is so that an embedded `base_url` path prefix is preserved and not doubled.
pub fn absolute_site_url(server_base: &str, resp_url: &str) -> String {
    if let Ok(base) = reqwest::Url::parse(server_base) {
        return format!("{}{}", base.origin().ascii_serialization(), resp_url);
    }
    // Fallback for values that are not valid absolute URLs.
    format!("{}{}", server_base.trim_end_matches('/'), resp_url)
}
