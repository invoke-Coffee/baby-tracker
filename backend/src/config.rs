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
    /// OpenID Connect sign-in; `None` (hidden) unless `OIDC_ISSUER_URL` is set.
    pub oidc: Option<OidcConfig>,
}

/// OpenID Connect: any standard provider, authorization code flow with PKCE.
#[derive(Clone)]
pub struct OidcConfig {
    pub issuer_url: String,
    pub client_id: String,
    /// Absent for a public client (PKCE only).
    pub client_secret: Option<String>,
    /// Defaults to `APP_ORIGIN` + `/api/v1/auth/oidc/callback`.
    pub redirect_url: String,
    /// The button says "Sign in with …".
    pub display_name: String,
    /// Give an identity that matches no user a new account.
    pub auto_create_users: bool,
    /// A `groups` claim value that makes the user an admin.
    pub admin_group: Option<String>,
    /// Hide password sign-in; the first admin can still use a password.
    pub disable_password: bool,
}

impl std::fmt::Debug for OidcConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OidcConfig")
            .field("issuer_url", &self.issuer_url)
            .field("client_id", &self.client_id)
            .field("client_secret", &self.client_secret.as_ref().map(|_| "…"))
            .field("redirect_url", &self.redirect_url)
            .finish_non_exhaustive()
    }
}

fn flag(name: &'static str) -> Result<bool, ConfigError> {
    match env::var(name)
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "" | "false" | "0" | "no" => Ok(false),
        "true" | "1" | "yes" => Ok(true),
        other => Err(ConfigError::Invalid(
            name,
            format!("{other:?} is not true or false"),
        )),
    }
}

fn optional(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

impl OidcConfig {
    fn from_env(app_origin: &str) -> Result<Option<Self>, ConfigError> {
        let Some(issuer_url) = optional("OIDC_ISSUER_URL") else {
            return Ok(None);
        };
        Ok(Some(Self {
            issuer_url,
            client_id: optional("OIDC_CLIENT_ID").ok_or(ConfigError::Missing("OIDC_CLIENT_ID"))?,
            client_secret: optional("OIDC_CLIENT_SECRET"),
            redirect_url: optional("OIDC_REDIRECT_URL")
                .unwrap_or_else(|| format!("{app_origin}/api/v1/auth/oidc/callback")),
            display_name: optional("OIDC_DISPLAY_NAME").unwrap_or_else(|| "single sign-on".into()),
            auto_create_users: flag("OIDC_AUTO_CREATE_USERS")?,
            admin_group: optional("OIDC_ADMIN_GROUP"),
            disable_password: flag("OIDC_DISABLE_PASSWORD")?,
        }))
    }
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
        let oidc = OidcConfig::from_env(&app_origin)?;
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
            oidc,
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
            oidc: None,
        }
    }
}
