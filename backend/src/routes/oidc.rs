//! OpenID Connect sign-in (when `OIDC_ISSUER_URL` is set): start, the
//! provider's callback, and linking identities from Settings.
//!
//! The callback ends in a redirect: to `/` signed in, to `/settings` after
//! linking, or to `/login?oidc_error=<code>`.

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use axum_extra::extract::{
    CookieJar,
    cookie::{Cookie, SameSite},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

use super::auth::sign_in;
use crate::{
    AppState,
    auth::{
        CurrentUser,
        oidc::{COOKIE, Claims, Oidc, OidcError, TTL},
    },
    db::{self, identities::Identity, users::User},
    error::{AppError, ErrorBody},
    extract::ClientIp,
};

fn enabled(state: &AppState) -> Result<&Arc<Oidc>, AppError> {
    state.oidc.as_ref().ok_or(AppError::FeatureDisabled)
}

fn pending_cookie(id: String) -> Cookie<'static> {
    Cookie::build((COOKIE, id))
        .http_only(true)
        .secure(true)
        .same_site(SameSite::Lax)
        .path("/")
        .max_age(cookie::time::Duration::seconds(TTL.as_secs() as i64))
        .build()
}

fn clear_pending() -> Cookie<'static> {
    Cookie::build((COOKIE, ""))
        .http_only(true)
        .secure(true)
        .same_site(SameSite::Lax)
        .path("/")
        .max_age(cookie::time::Duration::ZERO)
        .build()
}

/// Note the refusal in the log and the audit log, and send the browser back to sign-in.
async fn refuse(
    state: &AppState,
    ip: std::net::IpAddr,
    code: &'static str,
    reason: String,
) -> Result<Redirect, AppError> {
    tracing::info!(code, reason, "OIDC sign-in refused");
    db::audit::log(
        &state.pool,
        None,
        Some(ip),
        "login_failed",
        json!({ "method": "oidc", "code": code, "reason": reason }),
    )
    .await?;
    Ok(to_login(code))
}

fn to_login(code: &str) -> Redirect {
    Redirect::to(&format!("/login?oidc_error={code}"))
}

/// Go to the provider to sign in. Counts towards the per-IP sign-in limit.
#[utoipa::path(operation_id = "oidc_start", get, path = "/api/v1/auth/oidc/start", responses(
    (status = 303, description = "To the provider"),
    (status = 404, body = ErrorBody, description = "feature_disabled: OIDC isn't configured"),
))]
pub async fn start(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    jar: CookieJar,
) -> Result<Response, AppError> {
    let oidc = enabled(&state)?;
    if state.login_limiter.check(ip).is_err() {
        return Ok(to_login("too_many").into_response());
    }
    match oidc.start(None).await {
        Ok((url, id)) => Ok((jar.add(pending_cookie(id)), Redirect::to(&url)).into_response()),
        Err(e) => {
            tracing::warn!(error = %e, "OIDC start failed");
            Ok(to_login("provider").into_response())
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct LinkStart {
    /// Send the browser here.
    pub url: String,
}

/// Start linking an identity to yourself (from Settings). A POST, so the
/// `Origin` check applies; the page then sends the browser to `url`.
#[utoipa::path(operation_id = "oidc_link", post, path = "/api/v1/auth/oidc/link", security(("session" = [])), responses(
    (status = 200, body = LinkStart),
    (status = 404, body = ErrorBody, description = "feature_disabled"),
    (status = 503, body = ErrorBody, description = "oidc_unavailable: the provider can't be reached"),
))]
pub async fn link(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    jar: CookieJar,
) -> Result<impl IntoResponse, AppError> {
    let oidc = enabled(&state)?;
    let (url, id) = oidc.start(Some(me.user.id)).await.map_err(|e| {
        tracing::warn!(error = %e, "OIDC link start failed");
        AppError::OidcUnavailable
    })?;
    Ok((jar.add(pending_cookie(id)), Json(LinkStart { url })))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    /// Set by the provider when the person cancelled or it refused.
    pub error: Option<String>,
}

/// Where the provider sends the browser back.
#[utoipa::path(operation_id = "oidc_callback", get, path = "/api/v1/auth/oidc/callback", params(CallbackQuery), responses(
    (status = 303, description = "Signed in (to /), linked (to /settings), or refused (to /login?oidc_error=…)"),
))]
pub async fn callback(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    jar: CookieJar,
    Query(q): Query<CallbackQuery>,
) -> Result<Response, AppError> {
    let oidc = enabled(&state)?;
    let pending = jar
        .get(COOKIE)
        .map(|c| c.value().to_owned())
        .zip(q.state.as_deref())
        .and_then(|(id, s)| oidc.take(&id, s));
    let jar = jar.add(clear_pending());
    if let Some(e) = q.error {
        return Ok((
            jar,
            refuse(&state, ip, "cancelled", format!("provider said {e}")).await?,
        )
            .into_response());
    }
    let (Some(pending), Some(code)) = (pending, q.code) else {
        return Ok((
            jar,
            refuse(
                &state,
                ip,
                "expired",
                "unknown, expired or mismatched state".into(),
            )
            .await?,
        )
            .into_response());
    };
    let link_user = pending.link_user;
    let claims = match oidc.finish(code, pending).await {
        Ok(c) => c,
        Err(OidcError::Provider(e)) => {
            return Ok((jar, refuse(&state, ip, "provider", e).await?).into_response());
        }
        Err(OidcError::Rejected(e)) => {
            return Ok((jar, refuse(&state, ip, "rejected", e).await?).into_response());
        }
    };
    let email = claims.email.as_deref().filter(|_| claims.email_verified);

    // Linking from Settings.
    if let Some(user_id) = link_user {
        if !db::identities::link(&state.pool, user_id, &claims.issuer, &claims.subject, email)
            .await?
        {
            return Ok(
                (jar, Redirect::to("/settings?oidc_error=taken#sign-in-with")).into_response(),
            );
        }
        db::audit::log(
            &state.pool,
            Some(user_id),
            Some(ip),
            "oidc_linked",
            json!({ "issuer": claims.issuer, "how": "settings" }),
        )
        .await?;
        return Ok((jar, Redirect::to("/settings?oidc=linked#sign-in-with")).into_response());
    }

    let found = find_or_link(&state, &claims, ip).await?;
    if let Some(u) = found.as_ref().filter(|u| u.disabled) {
        return Ok((
            jar,
            refuse(
                &state,
                ip,
                "disabled",
                format!("{} is disabled", u.username),
            )
            .await?,
        )
            .into_response());
    }
    let Some(mut user) = found else {
        return Ok((
            jar,
            refuse(
                &state,
                ip,
                "unknown",
                format!("no user for {}", claims.subject),
            )
            .await?,
        )
            .into_response());
    };
    db::identities::used(&state.pool, &claims.issuer, &claims.subject, email).await?;
    if let Some(group) = &oidc.config.admin_group
        && !user.is_admin
        && claims.groups.iter().any(|g| g == group)
    {
        let changes = db::users::Changes {
            is_admin: Some(true),
            ..Default::default()
        };
        if let Some(u) = db::users::update(&state.pool, user.id, changes).await? {
            user = u;
            db::audit::log(
                &state.pool,
                Some(user.id),
                Some(ip),
                "admin_granted",
                json!({ "via": "oidc_group", "group": group }),
            )
            .await?;
        }
    }
    let (jar, _) = sign_in(
        &state,
        user,
        &headers,
        ip,
        jar,
        json!({ "method": "oidc", "issuer": claims.issuer }),
    )
    .await?;
    Ok((jar, Redirect::to("/")).into_response())
}

/// The linked user; or, at the first sign-in, a user with the same username,
/// or with the same email when the provider has verified it (then linked);
/// or a new user when `OIDC_AUTO_CREATE_USERS` is on.
async fn find_or_link(
    state: &AppState,
    c: &Claims,
    ip: std::net::IpAddr,
) -> Result<Option<User>, AppError> {
    let pool = &state.pool;
    if let Some(u) = db::identities::user_for(pool, &c.issuer, &c.subject).await? {
        return Ok(Some(u));
    }
    let email = c.email.as_deref().filter(|_| c.email_verified);
    let mut found = None;
    if let Some(name) = &c.preferred_username {
        found = db::identities::user_by_username(pool, name)
            .await?
            .map(|u| (u, "username"));
    }
    if found.is_none()
        && let Some(e) = email
    {
        found = db::identities::user_by_email(pool, e)
            .await?
            .map(|u| (u, "email"));
    }
    let auto = state
        .oidc
        .as_ref()
        .is_some_and(|o| o.config.auto_create_users);
    let (user, how) = match found {
        Some(f) => f,
        None if auto => {
            let username = new_username(c);
            let display = c.name.clone().unwrap_or_else(|| username.clone());
            let taken_email = match email {
                Some(e) => db::identities::user_by_email(pool, e).await?.is_some(),
                None => false,
            };
            let Some(u) = db::identities::create_user(
                pool,
                &username,
                &display,
                email.filter(|_| !taken_email),
            )
            .await?
            else {
                return Ok(None);
            };
            db::audit::log(
                pool,
                Some(u.id),
                Some(ip),
                "user_created",
                json!({ "via": "oidc", "username": u.username }),
            )
            .await?;
            (u, "created")
        }
        None => return Ok(None),
    };
    if !db::identities::link(pool, user.id, &c.issuer, &c.subject, email).await? {
        return Ok(None);
    }
    db::audit::log(
        pool,
        Some(user.id),
        Some(ip),
        "oidc_linked",
        json!({ "issuer": c.issuer, "how": how }),
    )
    .await?;
    Ok(Some(user))
}

/// A username for a new account: the provider's, cleaned to the allowed characters.
fn new_username(c: &Claims) -> String {
    let raw = c
        .preferred_username
        .clone()
        .or_else(|| {
            c.email
                .as_ref()
                .and_then(|e| e.split('@').next().map(str::to_owned))
        })
        .unwrap_or_default()
        .to_lowercase();
    let clean: String = raw
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || "._-".contains(*ch))
        .take(48)
        .collect();
    if clean.is_empty() {
        format!("user-{}", &Uuid::new_v4().simple().to_string()[..8])
    } else {
        clean
    }
}

/// Your linked identities.
#[utoipa::path(operation_id = "oidc_identities", get, path = "/api/v1/auth/oidc/identities", security(("session" = [])), responses((status = 200, body = Vec<Identity>)))]
pub async fn identities(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
) -> Result<Json<Vec<Identity>>, AppError> {
    Ok(Json(db::identities::list(&state.pool, me.user.id).await?))
}

/// Unlink one of your identities. Refused when it's your only way to sign in.
#[utoipa::path(operation_id = "oidc_unlink", delete, path = "/api/v1/auth/oidc/identities/{id}", params(("id" = Uuid, Path)),
    security(("session" = [])), responses(
    (status = 204), (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "last_sign_in_method"),
))]
pub async fn unlink(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    if !db::identities::other_ways_in(&state.pool, me.user.id, id).await? {
        return Err(AppError::Conflict {
            code: "last_sign_in_method",
            message: "this is your only way to sign in; add a password or passkey first",
        });
    }
    let issuer = db::identities::unlink(&state.pool, me.user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    db::audit::log(
        &state.pool,
        Some(me.user.id),
        Some(ip),
        "oidc_unlinked",
        json!({ "issuer": issuer }),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
