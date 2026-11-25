//! OpenID Connect client: provider discovery (lazy, cached, retried) and the
//! state of sign-ins in progress.
//!
//! The provider can be set up after the app: nothing is fetched until the
//! first sign-in, and a failed discovery is tried again next time. Keys are
//! re-fetched hourly, so the provider can rotate them.
//!
//! A sign-in in progress (state, nonce, PKCE verifier) is kept in memory for
//! ten minutes under a random id that a `__Host-oidc` cookie (SameSite=Lax)
//! carries to the callback. The design suggested a signed cookie; keeping it
//! server-side needs no signing key and the verifier never leaves the server.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use openidconnect::{
    AuthenticationFlow, AuthorizationCode, ClientId, ClientSecret, CsrfToken, IssuerUrl, Nonce,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, TokenResponse,
    core::{CoreClient, CoreJwsSigningAlgorithm, CoreProviderMetadata, CoreResponseType},
    reqwest,
};
use uuid::Uuid;

use crate::config::OidcConfig;

pub const COOKIE: &str = "__Host-oidc";
pub const TTL: Duration = Duration::from_secs(600);
const KEYS_TTL: Duration = Duration::from_secs(3600);
const MAX_PENDING: usize = 1000;

/// What the callback needs to finish a sign-in it started.
pub struct Pending {
    state: String,
    nonce: Nonce,
    verifier: PkceCodeVerifier,
    /// Set when a signed-in user is linking an identity from Settings.
    pub link_user: Option<Uuid>,
}

/// What the provider vouched for, from a verified ID token.
#[derive(Debug)]
pub struct Claims {
    pub issuer: String,
    pub subject: String,
    pub email: Option<String>,
    pub email_verified: bool,
    pub preferred_username: Option<String>,
    pub name: Option<String>,
    pub groups: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum OidcError {
    #[error("provider unavailable: {0}")]
    Provider(String),
    #[error("sign-in rejected: {0}")]
    Rejected(String),
}

pub struct Oidc {
    pub config: OidcConfig,
    http: reqwest::Client,
    meta: tokio::sync::Mutex<Option<(Instant, CoreProviderMetadata)>>,
    pending: Mutex<HashMap<String, (Instant, Pending)>>,
}

impl Oidc {
    pub fn new(config: OidcConfig) -> Self {
        let http = reqwest::ClientBuilder::new()
            // No redirects: they could take tokens somewhere else (SSRF).
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .expect("an HTTP client");
        Self {
            config,
            http,
            meta: tokio::sync::Mutex::default(),
            pending: Mutex::default(),
        }
    }

    async fn metadata(&self) -> Result<CoreProviderMetadata, OidcError> {
        let mut cached = self.meta.lock().await;
        if let Some((at, m)) = cached.as_ref()
            && at.elapsed() < KEYS_TTL
        {
            return Ok(m.clone());
        }
        let issuer = IssuerUrl::new(self.config.issuer_url.clone())
            .map_err(|e| OidcError::Provider(e.to_string()))?;
        let m = CoreProviderMetadata::discover_async(issuer, &self.http)
            .await
            .map_err(|e| OidcError::Provider(e.to_string()))?;
        *cached = Some((Instant::now(), m.clone()));
        Ok(m)
    }

    fn client(
        &self,
        meta: CoreProviderMetadata,
    ) -> Result<
        CoreClient<
            openidconnect::EndpointSet,
            openidconnect::EndpointNotSet,
            openidconnect::EndpointNotSet,
            openidconnect::EndpointNotSet,
            openidconnect::EndpointMaybeSet,
            openidconnect::EndpointMaybeSet,
        >,
        OidcError,
    > {
        let redirect = RedirectUrl::new(self.config.redirect_url.clone())
            .map_err(|e| OidcError::Provider(e.to_string()))?;
        Ok(CoreClient::from_provider_metadata(
            meta,
            ClientId::new(self.config.client_id.clone()),
            self.config.client_secret.clone().map(ClientSecret::new),
        )
        .set_redirect_uri(redirect))
    }

    /// The provider's sign-in URL, and the id for the `__Host-oidc` cookie.
    pub async fn start(&self, link_user: Option<Uuid>) -> Result<(String, String), OidcError> {
        let client = self.client(self.metadata().await?)?;
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let mut req = client
            .authorize_url(
                AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .add_scope(Scope::new("email".into()))
            .add_scope(Scope::new("profile".into()))
            .set_pkce_challenge(challenge);
        if self.config.admin_group.is_some() {
            req = req.add_scope(Scope::new("groups".into()));
        }
        let (url, state, nonce) = req.url();
        let id = CsrfToken::new_random().secret().clone();
        let mut m = self.pending.lock().expect("not poisoned");
        let now = Instant::now();
        m.retain(|_, (t, _)| now.duration_since(*t) < TTL);
        if m.len() >= MAX_PENDING {
            return Err(OidcError::Provider("too many sign-ins in progress".into()));
        }
        m.insert(
            id.clone(),
            (
                now,
                Pending {
                    state: state.secret().clone(),
                    nonce,
                    verifier,
                    link_user,
                },
            ),
        );
        Ok((url.to_string(), id))
    }

    /// The sign-in started under `cookie_id`, once, if `state` matches.
    pub fn take(&self, cookie_id: &str, state: &str) -> Option<Pending> {
        let (t, p) = self
            .pending
            .lock()
            .expect("not poisoned")
            .remove(cookie_id)?;
        let same = p.state.len() == state.len()
            && p.state
                .bytes()
                .zip(state.bytes())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0;
        (t.elapsed() < TTL && same).then_some(p)
    }

    /// Swap the code for tokens (with the PKCE verifier) and verify the ID
    /// token: signature, issuer, audience, expiry and nonce.
    pub async fn finish(&self, code: String, pending: Pending) -> Result<Claims, OidcError> {
        let client = self.client(self.metadata().await?)?;
        let token = client
            .exchange_code(AuthorizationCode::new(code))
            .map_err(|e| OidcError::Provider(e.to_string()))?
            .set_pkce_verifier(pending.verifier)
            .request_async(&self.http)
            .await
            .map_err(|e| OidcError::Rejected(format!("token exchange: {e}")))?;
        let id_token = token
            .id_token()
            .ok_or_else(|| OidcError::Rejected("no ID token".into()))?;
        let verifier = client.id_token_verifier().set_allowed_algs([
            CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
            CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha384,
            CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha512,
            CoreJwsSigningAlgorithm::RsaSsaPssSha256,
            CoreJwsSigningAlgorithm::EcdsaP256Sha256,
            CoreJwsSigningAlgorithm::EcdsaP384Sha384,
            CoreJwsSigningAlgorithm::EdDsa,
        ]);
        let claims = id_token
            .claims(&verifier, &pending.nonce)
            .map_err(|e| OidcError::Rejected(format!("ID token: {e}")))?;
        Ok(Claims {
            issuer: claims.issuer().to_string(),
            subject: claims.subject().to_string(),
            email: claims.email().map(|e| e.to_string()),
            email_verified: claims.email_verified() == Some(true),
            preferred_username: claims.preferred_username().map(|u| u.to_string()),
            name: claims
                .name()
                .and_then(|n| n.get(None))
                .map(|n| n.to_string()),
            // The token is verified by now; `groups` isn't a standard claim, so
            // read it from the payload directly.
            groups: groups(&id_token.to_string()),
        })
    }
}

/// The `groups` claim (a list of strings) from a JWT's payload.
fn groups(jwt: &str) -> Vec<String> {
    use base64::Engine;
    jwt.split('.')
        .nth(1)
        .and_then(|p| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(p.trim_end_matches('='))
                .ok()
        })
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("groups").cloned())
        .and_then(|g| serde_json::from_value(g).ok())
        .unwrap_or_default()
}
