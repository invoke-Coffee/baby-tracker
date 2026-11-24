//! Configuration from environment variables.

use std::{env, net::SocketAddr, path::PathBuf};

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub migration_database_url: String,
    pub app_origin: String,
    pub bind: SocketAddr,
    pub static_dir: PathBuf,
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

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let bind = env::var("BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
        Ok(Self {
            database_url: required("DATABASE_URL")?,
            migration_database_url: required("MIGRATION_DATABASE_URL")?,
            app_origin: required("APP_ORIGIN")?,
            bind: bind.parse().map_err(|e: std::net::AddrParseError| {
                ConfigError::Invalid("BIND", e.to_string())
            })?,
            static_dir: env::var("STATIC_DIR")
                .unwrap_or_else(|_| "/app/web".into())
                .into(),
        })
    }
}
