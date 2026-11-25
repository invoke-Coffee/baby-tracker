use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{
    AppState,
    auth::{CurrentUser, password, session, throttle},
    db::{self, sessions::SessionInfo, users::User},
    error::{AppError, ErrorBody},
    extract::{ApiJson, ClientIp, user_agent},
};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

/// Sign in. Sets the `__Host-session` cookie. Repeated failures for a name
/// make the next attempt wait (1 s, 2 s, 4 s … 5 min); there is no lockout.
#[utoipa::path(operation_id = "auth_login", post, path = "/api/v1/auth/login", request_body = LoginRequest, responses(
    (status = 200, body = User, description = "Signed in; cookie set"),
    (status = 401, body = ErrorBody, description = "invalid_credentials"),
    (status = 429, body = ErrorBody, description = "login_throttled or too_many_requests"),
))]
pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    jar: CookieJar,
    ApiJson(body): ApiJson<LoginRequest>,
) -> Result<impl IntoResponse, AppError> {
    if let Err(wait) = state.login_limiter.check(ip) {
        return Err(AppError::Throttled {
            code: "too_many_requests",
            retry_after_seconds: wait.as_secs().max(1),
        });
    }
    let name = body.username.trim().to_lowercase();
    if let Some((failures, since)) = db::throttle::get(&state.pool, &name).await? {
        let wait = throttle::delay_after(failures).as_secs_f64() - since;
        if wait > 0.0 {
            return Err(AppError::Throttled {
                code: "login_throttled",
                retry_after_seconds: wait.ceil() as u64,
            });
        }
    }

    let found = db::users::for_login(&state.pool, &name).await?;
    let (user, hash) = match found {
        Some((u, h)) => (Some(u), h),
        None => (None, None),
    };
    let ok = password::verify(body.password, hash.clone()).await? && hash.is_some();
    let Some(user) = user.filter(|_| ok) else {
        let failures = db::throttle::record_failure(&state.pool, &name).await?;
        db::audit::log(
            &state.pool,
            None,
            Some(ip),
            "login_failed",
            json!({ "username": name, "failures": failures }),
        )
        .await?;
        return Err(AppError::InvalidCredentials);
    };

    db::throttle::reset(&state.pool, &name).await?;
    if state
        .oidc
        .as_ref()
        .is_some_and(|o| o.config.disable_password)
        && !db::identities::is_first_admin(&state.pool, user.id).await?
    {
        return Err(AppError::PasswordDisabled);
    }
    sign_in(
        &state,
        user,
        &headers,
        ip,
        jar,
        json!({ "method": "password" }),
    )
    .await
}

/// Start a session for `user` (always a fresh id) and set its cookie. Every
/// way of signing in ends here.
pub(crate) async fn sign_in(
    state: &AppState,
    user: User,
    headers: &HeaderMap,
    ip: std::net::IpAddr,
    jar: CookieJar,
    details: serde_json::Value,
) -> Result<(CookieJar, Json<User>), AppError> {
    let (token, id) = session::new_token();
    let mut tx = state.pool.begin().await?;
    db::sessions::create(
        &mut *tx,
        &id,
        user.id,
        state.config.session_days,
        user_agent(headers).as_deref(),
        ip,
    )
    .await?;
    db::audit::log(&mut *tx, Some(user.id), Some(ip), "login", details).await?;
    tx.commit().await?;
    Ok((
        jar.add(session::cookie(token, state.config.session_days)),
        Json(user),
    ))
}

/// End this session and clear the cookie.
#[utoipa::path(operation_id = "auth_logout", post, path = "/api/v1/auth/logout", security(("session" = [])), responses((status = 204)))]
pub async fn logout(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    jar: CookieJar,
) -> Result<impl IntoResponse, AppError> {
    db::sessions::delete(&state.pool, &me.session_id).await?;
    Ok((jar.add(session::removal()), StatusCode::NO_CONTENT))
}

/// The signed-in user.
#[utoipa::path(operation_id = "auth_me", get, path = "/api/v1/auth/me", security(("session" = [])), responses(
    (status = 200, body = User),
    (status = 401, body = ErrorBody),
))]
pub async fn me(Extension(me): Extension<CurrentUser>) -> Json<User> {
    Json(me.user)
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct SessionsQuery {
    /// Admins only: another user's sessions.
    pub user_id: Option<Uuid>,
}

/// Live sessions of the current user (or, for admins, of `user_id`).
#[utoipa::path(operation_id = "auth_sessions", get, path = "/api/v1/auth/sessions", params(SessionsQuery), security(("session" = [])), responses(
    (status = 200, body = Vec<SessionInfo>),
    (status = 403, body = ErrorBody),
))]
pub async fn sessions(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Query(q): Query<SessionsQuery>,
) -> Result<Json<Vec<SessionInfo>>, AppError> {
    let user_id = match q.user_id {
        Some(id) if id != me.user.id => {
            me.require_admin()?;
            id
        }
        _ => me.user.id,
    };
    Ok(Json(
        db::sessions::list(&state.pool, user_id, &me.session_id).await?,
    ))
}

/// Log out one session: your own, or anyone's for admins.
#[utoipa::path(operation_id = "auth_delete_session", delete, path = "/api/v1/auth/sessions/{id}", params(("id" = String, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete_session(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let owner = db::sessions::owner(&state.pool, &id)
        .await?
        .ok_or(AppError::NotFound)?;
    if owner != me.user.id && !me.user.is_admin {
        return Err(AppError::NotFound);
    }
    db::sessions::delete(&state.pool, &id).await?;
    if owner != me.user.id {
        db::audit::log(
            &state.pool,
            Some(me.user.id),
            Some(ip),
            "session_revoked",
            json!({ "user_id": owner }),
        )
        .await?;
    }
    let jar = if id == me.session_id {
        jar.add(session::removal())
    } else {
        jar
    };
    Ok((jar, StatusCode::NO_CONTENT))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Revoked {
    pub revoked: u64,
}

/// Log out everywhere except here.
#[utoipa::path(operation_id = "auth_revoke_others", post, path = "/api/v1/auth/sessions/revoke-others", security(("session" = [])),
    responses((status = 200, body = Revoked)))]
pub async fn revoke_others(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
) -> Result<Json<Revoked>, AppError> {
    let revoked =
        db::sessions::delete_others(&state.pool, me.user.id, Some(&me.session_id)).await?;
    db::audit::log(
        &state.pool,
        Some(me.user.id),
        Some(ip),
        "sessions_revoked",
        json!({ "count": revoked }),
    )
    .await?;
    Ok(Json(Revoked { revoked }))
}
