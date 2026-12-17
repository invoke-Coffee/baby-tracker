use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::{
    AppState,
    auth::{CurrentUser, password},
    db::{self, users::User},
    error::{AppError, ErrorBody, is_unique_violation},
    extract::{ApiJson, ClientIp},
};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateUser {
    /// Lower-case letters, digits, `.`, `_`, `-`; up to 64 characters.
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub password: String,
    #[serde(default)]
    pub is_admin: bool,
}

/// Only the fields present change. `email: null` clears it.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateUser {
    pub display_name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub email: Option<Option<String>>,
    pub password: Option<String>,
    /// Required when changing your own password.
    pub current_password: Option<String>,
    /// Admins only.
    pub is_admin: Option<bool>,
    /// Admins only, not for yourself. Disabling ends the user's sessions and
    /// stops every way of signing in; enabling lets them back.
    pub disabled: Option<bool>,
}

/// Tell "absent" (None) from "null" (Some(None)).
fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

struct Errors(Map<String, Value>);
impl Errors {
    fn new() -> Self {
        Self(Map::new())
    }
    fn add(&mut self, field: &str, msg: &str) {
        self.0.insert(field.into(), msg.into());
    }
    fn finish(self) -> Result<(), AppError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(AppError::Validation(Value::Object(self.0)))
        }
    }
}

fn check_username(e: &mut Errors, u: &str) {
    let ok = (1..=64).contains(&u.len())
        && u.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c));
    if !ok {
        e.add("username", "1-64 characters: a-z, 0-9, '.', '_' or '-'");
    }
}
fn check_display_name(e: &mut Errors, n: &str) {
    if n.trim().is_empty() || n.chars().count() > 100 {
        e.add("display_name", "1-100 characters");
    }
}
fn check_email(e: &mut Errors, m: &str) {
    if m.len() > 254 || !m.contains('@') || m.starts_with('@') || m.ends_with('@') {
        e.add("email", "not an email address");
    }
}
fn check_password(e: &mut Errors, p: &str) {
    if p.chars().count() < password::MIN_LEN || p.len() > password::MAX_LEN {
        e.add("password", "at least 8 characters");
    }
}

/// Everyone in the household.
#[utoipa::path(operation_id = "users_list", get, path = "/api/v1/users", security(("session" = [])), responses((status = 200, body = Vec<User>)))]
pub async fn list(State(state): State<AppState>) -> Result<Json<Vec<User>>, AppError> {
    Ok(Json(db::users::list(&state.pool).await?))
}

/// Add a user (admins only).
#[utoipa::path(operation_id = "users_create", post, path = "/api/v1/users", request_body = CreateUser, security(("session" = [])), responses(
    (status = 201, body = User),
    (status = 403, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "username_taken or email_taken"),
    (status = 422, body = ErrorBody),
))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    ApiJson(b): ApiJson<CreateUser>,
) -> Result<(StatusCode, Json<User>), AppError> {
    me.require_admin()?;
    let username = b.username.trim().to_lowercase();
    let email = b.email.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let mut e = Errors::new();
    check_username(&mut e, &username);
    check_display_name(&mut e, &b.display_name);
    if let Some(m) = email {
        check_email(&mut e, m);
    }
    check_password(&mut e, &b.password);
    e.finish()?;

    let hash = password::hash(b.password).await?;
    let mut tx = state.pool.begin().await?;
    let user = db::users::create(
        &mut *tx,
        db::users::NewUser {
            username: &username,
            display_name: b.display_name.trim(),
            email,
            password_hash: &hash,
            is_admin: b.is_admin,
        },
    )
    .await
    .map_err(unique_errors)?;
    db::audit::log(
        &mut *tx,
        Some(me.user.id),
        Some(ip),
        "user_created",
        json!({ "user_id": user.id, "is_admin": user.is_admin }),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(user)))
}

fn unique_errors(e: sqlx::Error) -> AppError {
    if is_unique_violation(&e, "users_username_key") {
        AppError::Conflict {
            code: "username_taken",
            message: "that username is taken",
        }
    } else if is_unique_violation(&e, "users_email_key") {
        AppError::Conflict {
            code: "email_taken",
            message: "that email belongs to another user",
        }
    } else {
        e.into()
    }
}

/// Change a user. Yourself: name, email, password (with `current_password`).
/// Admins: anyone, including the admin flag. A password change ends that
/// user's other sessions.
#[utoipa::path(operation_id = "users_update", patch, path = "/api/v1/users/{id}", params(("id" = Uuid, Path)), request_body = UpdateUser,
    security(("session" = [])), responses(
    (status = 200, body = User),
    (status = 403, body = ErrorBody),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "last_admin or email_taken"),
    (status = 422, body = ErrorBody),
))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateUser>,
) -> Result<Json<User>, AppError> {
    let is_self = id == me.user.id;
    if !is_self {
        me.require_admin()?;
    }
    if b.is_admin.is_some() || b.disabled.is_some() {
        me.require_admin()?;
    }
    if is_self && b.disabled == Some(true) {
        return Err(crate::error::invalid(
            "disabled",
            "you can't disable yourself",
        ));
    }
    let email = b
        .email
        .as_ref()
        .map(|m| m.as_deref().map(str::trim).filter(|s| !s.is_empty()));
    let mut e = Errors::new();
    if let Some(n) = &b.display_name {
        check_display_name(&mut e, n);
    }
    if let Some(Some(m)) = email {
        check_email(&mut e, m);
    }
    if let Some(p) = &b.password {
        check_password(&mut e, p);
        if is_self && b.current_password.is_none() {
            e.add("current_password", "required to change your own password");
        }
    }
    e.finish()?;

    if let (Some(_), true) = (&b.password, is_self) {
        let stored = db::users::password_hash(&state.pool, id).await?;
        if !password::verify(b.current_password.clone().unwrap_or_default(), stored).await? {
            return Err(AppError::Validation(
                json!({ "current_password": "wrong password" }),
            ));
        }
    }
    let hash = match b.password {
        Some(p) => Some(password::hash(p).await?),
        None => None,
    };

    let mut tx = state.pool.begin().await?;
    if b.is_admin == Some(false) {
        // Lock the admins so two demotions can't race past this check.
        sqlx::query("SELECT id FROM users WHERE is_admin FOR UPDATE")
            .execute(&mut *tx)
            .await?;
        let target_is_admin: bool = sqlx::query_scalar("SELECT is_admin FROM users WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or(false);
        if target_is_admin && db::users::admin_count(&mut *tx).await? <= 1 {
            return Err(AppError::Conflict {
                code: "last_admin",
                message: "the household needs at least one admin",
            });
        }
    }
    let changes = db::users::Changes {
        display_name: b.display_name.as_deref().map(str::trim),
        email,
        password_hash: hash.as_deref(),
        is_admin: b.is_admin,
        disabled: b.disabled,
    };
    let user = db::users::update(&mut *tx, id, changes)
        .await
        .map_err(unique_errors)?
        .ok_or(AppError::NotFound)?;
    let mut fields = vec![];
    if b.display_name.is_some() {
        fields.push("display_name");
    }
    if b.email.is_some() {
        fields.push("email");
    }
    if hash.is_some() {
        fields.push("password");
    }
    if b.is_admin.is_some() {
        fields.push("is_admin");
    }
    if b.disabled.is_some() {
        fields.push("disabled");
    }
    let mut ended = 0;
    if b.disabled == Some(true) {
        ended = db::sessions::delete_others(&mut *tx, id, None).await?;
    } else if hash.is_some() {
        let keep = is_self.then_some(me.session_id.as_str());
        ended = db::sessions::delete_others(&mut *tx, id, keep).await?;
    }
    db::audit::log(
        &mut *tx,
        Some(me.user.id),
        Some(ip),
        "user_changed",
        json!({ "user_id": id, "fields": fields, "sessions_ended": ended }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(user))
}
