use blogstore_server::config::Config;

#[test]
fn test_config_defaults() {
    let config = Config::default();
    assert_eq!(config.server.host, "0.0.0.0");
    assert_eq!(config.server.port, 8080);
    assert_eq!(config.database.path, "data/blogstore.db");
    assert_eq!(config.site.name, "My Blog");
    assert_eq!(config.minio.region, "us-east-1");
    assert_eq!(config.cache.max_capacity, 200);
    assert_eq!(config.cache.ttl_seconds, 3600);
    assert!(config.auth.api_key.is_none());
}

#[test]
fn test_config_base_url_default_empty() {
    let config = Config::default();
    assert_eq!(config.server.base_url, "");
}

#[test]
fn test_config_serde_deserialize() {
    let toml_str = r#"
[server]
host = "127.0.0.1"
port = 9090
base_url = "/blog"

[database]
path = "/tmp/test.db"

[site]
name = "Test Blog"
description = "A test"

[minio]
endpoint = "http://minio:9000"
bucket = "test-bucket"
access_key = "admin"
secret_key = "secret"
region = "cn-north-1"

[auth]
api_key = "test-key"

[cache]
max_capacity = 100
ttl_seconds = 600
"#;

    let config: Config = toml::from_str(toml_str).unwrap();
    assert_eq!(config.server.host, "127.0.0.1");
    assert_eq!(config.server.port, 9090);
    assert_eq!(config.server.base_url, "/blog");
    assert_eq!(config.database.path, "/tmp/test.db");
    assert_eq!(config.site.name, "Test Blog");
    assert_eq!(config.site.description, "A test");
    assert_eq!(config.minio.endpoint.unwrap(), "http://minio:9000");
    assert_eq!(config.minio.bucket.unwrap(), "test-bucket");
    assert_eq!(config.minio.access_key.unwrap(), "admin");
    assert_eq!(config.minio.secret_key.unwrap(), "secret");
    assert_eq!(config.minio.region, "cn-north-1");
    assert_eq!(config.auth.api_key.unwrap(), "test-key");
    assert_eq!(config.cache.max_capacity, 100);
    assert_eq!(config.cache.ttl_seconds, 600);
}

#[test]
fn test_config_partial_override() {
    let toml_str = r#"
[server]
port = 3000
"#;

    let config: Config = toml::from_str(toml_str).unwrap();
    // Should use defaults for unset fields
    assert_eq!(config.server.host, "0.0.0.0");
    assert_eq!(config.server.port, 3000);
    assert_eq!(config.database.path, "data/blogstore.db");
}
