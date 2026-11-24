use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::Serialize;
use uuid::Uuid;

use super::{
    children::get_child,
    page::{Page, PageQuery, next_cursor},
};
use crate::{
    AppState,
    db::{self, Ts, diapers::Diaper},
    domain::retention::TRASH_DAYS,
    error::{AppError, ErrorBody},
};

/// One timeline entry. `type` says which record `data` is.
#[derive(Serialize, utoipa::ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Entry {
    Diaper { id: Uuid, at: Ts, data: Diaper },
}

impl Entry {
    fn key(&self) -> (Ts, Uuid) {
        match self {
            Entry::Diaper { at, id, .. } => (*at, *id),
        }
    }
}

/// Everything logged for a child, newest first. Diapers only, for now.
#[utoipa::path(operation_id = "timeline_timeline", get, path = "/api/v1/children/{id}/timeline", params(("id" = Uuid, Path), PageQuery),
    security(("session" = [])), responses((status = 200, body = Page<Entry>), (status = 404, body = ErrorBody)))]
pub async fn timeline(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Entry>>, AppError> {
    get_child(&state, id).await?;
    let limit = q.limit();
    let diapers = db::diapers::page(&state.pool, id, q.from, q.to, q.before()?, limit).await?;
    let items: Vec<Entry> = diapers
        .into_iter()
        .map(|d| Entry::Diaper {
            id: d.id,
            at: d.at,
            data: d,
        })
        .collect();
    let next_cursor = next_cursor(&items, limit, Entry::key);
    Ok(Json(Page { items, next_cursor }))
}

/// A deleted record that can still be restored.
#[derive(Serialize, utoipa::ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Deleted {
    Diaper {
        id: Uuid,
        deleted_at: Ts,
        data: Diaper,
    },
}

/// Recently deleted: everything deleted in the last 30 days, newest first.
#[utoipa::path(operation_id = "timeline_trash", get, path = "/api/v1/trash", security(("session" = [])), responses((status = 200, body = Vec<Deleted>)))]
pub async fn trash(State(state): State<AppState>) -> Result<Json<Vec<Deleted>>, AppError> {
    let diapers = db::diapers::trash(&state.pool, TRASH_DAYS).await?;
    Ok(Json(
        diapers
            .into_iter()
            .map(|d| Deleted::Diaper {
                id: d.id,
                deleted_at: d.deleted_at.expect("trash rows are deleted"),
                data: d,
            })
            .collect(),
    ))
}
