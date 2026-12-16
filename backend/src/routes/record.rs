//! Turning the data layer's outcomes into answers, the same way for every
//! record type: 201/200 for creates, 409s with details, 422 for bad input.

use axum::{Json, http::StatusCode};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts,
        generic::{Created, Edit, Record, Restored, Stopped},
    },
    error::{AppError, invalid},
};

/// Phones' clocks drift a little; a few minutes ahead is fine.
pub fn not_future(field: &str, at: Ts) -> Result<Ts, AppError> {
    if at.0 > jiff::Timestamp::now() + jiff::SignedDuration::from_mins(5) {
        return Err(invalid(field, "can't be in the future"));
    }
    Ok(at)
}

pub fn clean_note(n: Option<String>) -> Result<Option<String>, AppError> {
    let n = n.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    if n.as_ref().is_some_and(|s| s.chars().count() > 1000) {
        return Err(invalid("note", "up to 1000 characters"));
    }
    Ok(n)
}

/// For PATCH: a present note is cleaned; absent stays absent.
pub fn clean_note_change(n: Option<Option<String>>) -> Result<Option<Option<String>>, AppError> {
    n.map(clean_note).transpose()
}

pub fn timer_running<R: Serialize>(running: Option<R>) -> AppError {
    AppError::ConflictWith {
        code: "timer_already_running",
        message: "a timer of this kind is already running",
        details: json!({ "running": running }),
    }
}

/// Answer a create or start. `same_scope` says whether an existing record
/// with this id belongs where the request put it (the same child).
pub async fn created<R: Record, F, Fut>(
    tx: sqlx::Transaction<'_, sqlx::Postgres>,
    result: Created<R>,
    same_scope: impl Fn(&R) -> bool,
    running: F,
) -> Result<(StatusCode, Json<R>), AppError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = sqlx::Result<Option<R>>>,
{
    match result {
        Created::New(r) => {
            tx.commit().await?;
            Ok((StatusCode::CREATED, Json(r)))
        }
        Created::Existing(r) if same_scope(&r) => Ok((StatusCode::OK, Json(r))),
        Created::Existing(_) => Err(AppError::Conflict {
            code: "id_conflict",
            message: "that id is already used",
        }),
        Created::Running => {
            // The insert failed, so the transaction is aborted; read outside it.
            tx.rollback().await?;
            Err(timer_running(running().await?))
        }
    }
}

/// 409 `edit_conflict`, with the current version for the client to merge.
pub fn conflict<R: Serialize>(current: R) -> AppError {
    AppError::ConflictWith {
        code: "edit_conflict",
        message: "someone changed this entry; here is the current version",
        details: json!({ "current": current }),
    }
}

pub fn edited<R: Serialize>(e: Edit<R>) -> Result<R, AppError> {
    match e {
        Edit::Done(r) => Ok(r),
        Edit::NotFound => Err(AppError::NotFound),
        Edit::Conflict(current) => Err(conflict(current)),
        Edit::Invalid(field, msg) => Err(invalid(field, msg)),
    }
}

pub fn stopped<R>(s: Stopped<R>) -> Result<R, AppError> {
    match s {
        Stopped::Done(r) => Ok(r),
        Stopped::NotFound => Err(AppError::NotFound),
        Stopped::TooEarly => Err(invalid("ended_at", "can't be before the start")),
    }
}

pub async fn delete<R: Record>(
    state: &AppState,
    me: &CurrentUser,
    id: Uuid,
) -> Result<StatusCode, AppError> {
    let mut tx = state.pool.begin().await?;
    db::generic::delete::<R>(&mut tx, me.user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn restore<R: Record>(
    state: &AppState,
    me: &CurrentUser,
    id: Uuid,
) -> Result<Json<R>, AppError> {
    let mut tx = state.pool.begin().await?;
    match db::generic::restore::<R>(&mut tx, me.user.id, id).await? {
        Restored::Done(r) => {
            tx.commit().await?;
            Ok(Json(r))
        }
        Restored::NotFound => Err(AppError::NotFound),
        Restored::TimerRunning => {
            tx.rollback().await?;
            Err(AppError::Conflict {
                code: "timer_already_running",
                message: "stop the running timer before restoring this one",
            })
        }
    }
}

/// One record by id (deleted ones too, until purged).
pub async fn fetch<R: Record>(state: &AppState, id: Uuid) -> Result<Json<R>, AppError> {
    db::generic::get::<R>(&state.pool, id)
        .await?
        .map(Json)
        .ok_or(AppError::NotFound)
}
