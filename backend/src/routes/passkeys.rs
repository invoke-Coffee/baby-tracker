//! Passkeys: register one after signing in, then sign in with it without a
//! name or password (a discoverable credential). Password sign-in always
//! stays available.

use std::sync::Arc;

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;
use webauthn_rs::prelude::{CredentialID, PublicKeyCredential, RegisterPublicKeyCredential};

use super::auth::sign_in;
use crate::{
    AppState,
    auth::{
        CurrentUser,
        passkeys::{Passkeys, Pending},
    },
    db::{self, passkeys::PasskeyInfo, users::User},
    error::{AppError, ErrorBody, invalid, is_unique_violation},
    extract::{ApiJson, ClientIp},
};

/// At most this many passkeys per person.
const MAX_PER_USER: usize = 20;

/// The ways to sign in on this server. Public, for the sign-in screen.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Methods {
    /// False when OIDC_DISABLE_PASSWORD is on (the first admin can still use one).
    pub password: bool,
    pub passkeys: bool,
    /// The OpenID Connect provider's name for the button, when it's configured.
    pub oidc: Option<String>,
}

#[utoipa::path(operation_id = "auth_methods", get, path = "/api/v1/auth/methods", responses((status = 200, body = Methods)))]
pub async fn methods(State(state): State<AppState>) -> Json<Methods> {
    Json(Methods {
        password: !state
            .oidc
            .as_ref()
            .is_some_and(|o| o.config.disable_password),
        passkeys: state.passkeys.is_some(),
        oidc: state.oidc.as_ref().map(|o| o.config.display_name.clone()),
    })
}

/// A challenge for the browser: pass `options` to `navigator.credentials`
/// (`create` or `get`), then send the answer back with `challenge_id`.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Challenge {
    pub challenge_id: Uuid,
    /// WebAuthn options as JSON, binary fields in base64url.
    #[schema(value_type = Value)]
    pub options: Value,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RegisterStart {
    /// What to call it, e.g. "Sam's iPhone". 1 to 60 characters.
    pub name: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RegisterFinish {
    pub challenge_id: Uuid,
    /// The `PublicKeyCredential` from `navigator.credentials.create`, binary fields in base64url.
    #[schema(value_type = Value)]
    pub credential: RegisterPublicKeyCredential,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoginFinish {
    pub challenge_id: Uuid,
    /// The `PublicKeyCredential` from `navigator.credentials.get`, binary fields in base64url.
    #[schema(value_type = Value)]
    pub credential: PublicKeyCredential,
}

fn enabled(state: &AppState) -> Result<&Arc<Passkeys>, AppError> {
    state.passkeys.as_ref().ok_or(AppError::FeatureDisabled)
}

fn park(pk: &Passkeys, p: Pending) -> Result<Uuid, AppError> {
    pk.put(p).ok_or(AppError::Throttled {
        code: "too_many_requests",
        retry_after_seconds: 60,
    })
}

fn exists() -> AppError {
    AppError::Conflict {
        code: "passkey_exists",
        message: "that passkey is added already",
    }
}

fn options(v: impl Serialize) -> Result<Value, AppError> {
    serde_json::to_value(v).map_err(|e| AppError::Internal(e.to_string()))
}

/// Your passkeys.
#[utoipa::path(operation_id = "passkeys_list", get, path = "/api/v1/auth/passkeys", security(("session" = [])), responses((status = 200, body = Vec<PasskeyInfo>)))]
pub async fn list(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
) -> Result<Json<Vec<PasskeyInfo>>, AppError> {
    Ok(Json(db::passkeys::list(&state.pool, me.user.id).await?))
}

/// Start adding a passkey for yourself.
#[utoipa::path(operation_id = "passkeys_register_start", post, path = "/api/v1/auth/passkeys/register/start", request_body = RegisterStart,
    security(("session" = [])), responses(
    (status = 200, body = Challenge),
    (status = 404, body = ErrorBody, description = "feature_disabled: APP_ORIGIN can't be a relying party"),
    (status = 409, body = ErrorBody, description = "too_many_passkeys"),
    (status = 422, body = ErrorBody),
))]
pub async fn register_start(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(body): ApiJson<RegisterStart>,
) -> Result<Json<Challenge>, AppError> {
    let pk = enabled(&state)?;
    let name = body.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(invalid("name", "Give it a name of 1 to 60 characters."));
    }
    let existing = db::passkeys::credential_ids(&state.pool, me.user.id).await?;
    if existing.len() >= MAX_PER_USER {
        return Err(AppError::Conflict {
            code: "too_many_passkeys",
            message: "you have 20 passkeys already; remove one first",
        });
    }
    let u = &me.user;
    let exclude: Vec<CredentialID> = existing;
    let (ccr, reg) = pk
        .webauthn
        .start_passkey_registration(u.id, &u.username, &u.display_name, Some(exclude))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    // Sign-in has no name to look keys up by, so the key must be
    // discoverable (stored on the authenticator). Passkey providers do this
    // anyway; asking makes security keys do it too, or refuse.
    let mut opts = options(ccr)?;
    if let Some(sel) = opts.pointer_mut("/publicKey/authenticatorSelection") {
        sel["residentKey"] = json!("required");
        sel["requireResidentKey"] = json!(true);
    }
    let challenge_id = park(
        pk,
        Pending::Register {
            user_id: u.id,
            name,
            state: reg,
        },
    )?;
    Ok(Json(Challenge {
        challenge_id,
        options: opts,
    }))
}

/// Finish adding a passkey.
#[utoipa::path(operation_id = "passkeys_register_finish", post, path = "/api/v1/auth/passkeys/register/finish", request_body = RegisterFinish,
    security(("session" = [])), responses(
    (status = 201, body = PasskeyInfo),
    (status = 401, body = ErrorBody, description = "passkey_failed"),
    (status = 409, body = ErrorBody, description = "passkey_exists"),
))]
pub async fn register_finish(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    ApiJson(body): ApiJson<RegisterFinish>,
) -> Result<impl IntoResponse, AppError> {
    let pk = enabled(&state)?;
    let Some(Pending::Register {
        user_id,
        name,
        state: reg,
    }) = pk.take(body.challenge_id)
    else {
        return Err(AppError::PasskeyFailed);
    };
    if user_id != me.user.id {
        return Err(AppError::PasskeyFailed);
    }
    // webauthn-rs refuses an excluded key as an "altered algorithm"; say what happened.
    if db::passkeys::exists(&state.pool, body.credential.raw_id.as_slice()).await? {
        return Err(exists());
    }
    let passkey = pk
        .webauthn
        .finish_passkey_registration(&body.credential, &reg)
        .map_err(|e| {
            tracing::info!(error = %e, "passkey registration refused");
            AppError::PasskeyFailed
        })?;
    let mut tx = state.pool.begin().await?;
    let info = db::passkeys::create(&mut *tx, user_id, &name, &passkey)
        .await
        .map_err(|e| {
            if is_unique_violation(&e, "passkeys_credential_id_key") {
                exists()
            } else {
                e.into()
            }
        })?;
    db::audit::log(
        &mut *tx,
        Some(user_id),
        Some(ip),
        "passkey_added",
        json!({ "passkey_id": info.id, "name": info.name }),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(info)))
}

/// Remove one of your passkeys. (Remove it from the phone's password manager too.)
#[utoipa::path(operation_id = "passkeys_delete", delete, path = "/api/v1/auth/passkeys/{id}", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = state.pool.begin().await?;
    let name = db::passkeys::delete(&mut *tx, me.user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    db::audit::log(
        &mut *tx,
        Some(me.user.id),
        Some(ip),
        "passkey_removed",
        json!({ "passkey_id": id, "name": name }),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Start signing in with a passkey. Counts towards the per-IP sign-in limit.
#[utoipa::path(operation_id = "passkeys_login_start", post, path = "/api/v1/auth/passkeys/login/start", responses(
    (status = 200, body = Challenge),
    (status = 404, body = ErrorBody, description = "feature_disabled"),
    (status = 429, body = ErrorBody, description = "too_many_requests"),
))]
pub async fn login_start(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
) -> Result<Json<Challenge>, AppError> {
    let pk = enabled(&state)?;
    if let Err(wait) = state.login_limiter.check(ip) {
        return Err(AppError::Throttled {
            code: "too_many_requests",
            retry_after_seconds: wait.as_secs().max(1),
        });
    }
    let (mut rcr, auth) = pk
        .webauthn
        .start_discoverable_authentication()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    // The app asks when the button is pressed, not through autofill.
    rcr.mediation = None;
    let challenge_id = park(pk, Pending::Login(auth))?;
    Ok(Json(Challenge {
        challenge_id,
        options: options(rcr)?,
    }))
}

/// Finish signing in with a passkey. Sets the session cookie, as password sign-in does.
#[utoipa::path(operation_id = "passkeys_login_finish", post, path = "/api/v1/auth/passkeys/login/finish", request_body = LoginFinish, responses(
    (status = 200, body = User, description = "Signed in; cookie set"),
    (status = 401, body = ErrorBody, description = "passkey_failed"),
))]
pub async fn login_finish(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    jar: CookieJar,
    ApiJson(body): ApiJson<LoginFinish>,
) -> Result<impl IntoResponse, AppError> {
    let pk = enabled(&state)?;
    match check(&state, pk, &body).await? {
        Ok((user, passkey_id)) => {
            sign_in(
                &state,
                user,
                &headers,
                ip,
                jar,
                json!({ "method": "passkey", "passkey_id": passkey_id }),
            )
            .await
        }
        Err(reason) => {
            tracing::info!(reason, "passkey sign-in refused");
            db::audit::log(
                &state.pool,
                None,
                Some(ip),
                "login_failed",
                json!({ "method": "passkey", "reason": reason }),
            )
            .await?;
            Err(AppError::PasskeyFailed)
        }
    }
}

/// The user and passkey id, or why the answer was refused.
async fn check(
    state: &AppState,
    pk: &Passkeys,
    body: &LoginFinish,
) -> Result<Result<(User, Uuid), String>, AppError> {
    let Some(Pending::Login(auth)) = pk.take(body.challenge_id) else {
        return Ok(Err("unknown or expired challenge".into()));
    };
    let Ok((user_id, cred_id)) = pk
        .webauthn
        .identify_discoverable_authentication(&body.credential)
    else {
        return Ok(Err("no user handle".into()));
    };
    let Some((id, mut passkey)) = db::passkeys::find(&state.pool, user_id, cred_id).await? else {
        return Ok(Err("unknown passkey".into()));
    };
    let result =
        match pk
            .webauthn
            .finish_discoverable_authentication_v2(&body.credential, auth, &passkey)
        {
            Ok(r) => r,
            Err(e) => return Ok(Err(e.to_string())),
        };
    let changed = passkey.update_credential(&result) == Some(true);
    db::passkeys::used(&state.pool, id, changed.then_some(&passkey)).await?;
    match db::users::get(&state.pool, user_id).await? {
        Some(user) if !user.disabled => Ok(Ok((user, id))),
        Some(_) => Ok(Err("user disabled".into())),
        None => Ok(Err("user gone".into())),
    }
}
