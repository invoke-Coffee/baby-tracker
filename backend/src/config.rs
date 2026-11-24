//! Configuration from environment variables.

use std::{env, net::SocketAddr, path::PathBuf};

use ipnetwork::IpNetwork;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub migration_database_url: String,
    /// The app's URL, e.g. `https://baby.example.com`. State-changing
    /// requests must carry exactly this `Origin`.
    pub app_origin: String,
    pub bind: SocketAddr,
    pub static_dir: PathBuf,
    /// Where uploaded documents are stored (a volume; never the web root).
    pub upload_dir: PathBuf,
    /// The largest upload accepted, in bytes.
    pub max_upload_bytes: usize,
    /// Days a session lasts without use.
    pub session_days: i64,
    /// First admin, created only when there are no users.
    pub admin: Option<(String, String)>,
    /// Peers whose `X-Forwarded-For` is believed (the reverse proxy).
    pub trusted_proxies: Vec<IpNetwork>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0} must be set")]
    Missing(&'static str),
    #[error("{0} is invalid: {1}")]
    Invalid(&'static str, String),
}

fn required(name: &'static str) -> Result<String, ConfigError> {
    env::var(name).map_err(|_| ConfigError::Missing(name))
}

fn parse<T: std::str::FromStr>(name: &'static str, default: &str) -> Result<T, ConfigError>
where
    T::Err: std::fmt::Display,
{
    env::var(name)
        .unwrap_or_else(|_| default.into())
        .parse()
        .map_err(|e: T::Err| ConfigError::Invalid(name, e.to_string()))
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let admin = match (env::var("ADMIN_USERNAME"), env::var("ADMIN_PASSWORD")) {
            (Ok(u), Ok(p)) if !u.is_empty() && !p.is_empty() => Some((u, p)),
            _ => None,
        };
        let trusted_proxies = env::var("TRUSTED_PROXIES")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.parse().map_err(|e: ipnetwork::IpNetworkError| {
                    ConfigError::Invalid("TRUSTED_PROXIES", e.to_string())
                })
            })
            .collect::<Result<_, _>>()?;
        let app_origin = required("APP_ORIGIN")?.trim_end_matches('/').to_owned();
        Ok(Self {
            database_url: required("DATABASE_URL")?,
            migration_database_url: required("MIGRATION_DATABASE_URL")?,
            app_origin,
            bind: parse("BIND", "0.0.0.0:8080")?,
            static_dir: env::var("STATIC_DIR")
                .unwrap_or_else(|_| "/app/web".into())
                .into(),
            upload_dir: env::var("UPLOAD_DIR")
                .unwrap_or_else(|_| "/data/uploads".into())
                .into(),
            max_upload_bytes: parse::<usize>("MAX_UPLOAD_MB", "20")? << 20,
            session_days: parse("SESSION_DAYS", "30")?,
            admin,
            trusted_proxies,
        })
    }

    /// A config for tests and tools: no admin, no proxies.
    pub fn for_tests(app_origin: &str) -> Self {
        Self {
            database_url: String::new(),
            migration_database_url: String::new(),
            app_origin: app_origin.into(),
            bind: "127.0.0.1:0".parse().unwrap(),
            static_dir: PathBuf::new(),
            upload_dir: std::env::temp_dir().join(format!("bt-uploads-{}", uuid::Uuid::new_v4())),
            max_upload_bytes: 20 << 20,
            session_days: 30,
            admin: None,
            trusted_proxies: vec!["127.0.0.1/32".parse().unwrap()],
        }
    }
}
