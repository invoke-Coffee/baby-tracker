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
    db::{
        self, Ts,
        appointments::Appointment,
        baths::Bath,
        diapers::Diaper,
        documents::Document,
        feeds::Feed,
        generic::{self as g, Record},
        measurements::Measurement,
        medications::Dose,
        pumps::Pump,
        sleeps::Sleep,
        stash::Adjustment,
        temperatures::Temperature,
        test_results::TestResult,
    },
    domain::retention::TRASH_DAYS,
    error::{AppError, ErrorBody},
};

/// One timeline entry. `type` says which record `data` is; `at` is when it
/// happened (a timer's start).
#[derive(Serialize, utoipa::ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Entry {
    Diaper { id: Uuid, at: Ts, data: Diaper },
    Feed { id: Uuid, at: Ts, data: Feed },
    Sleep { id: Uuid, at: Ts, data: Sleep },
    Pump { id: Uuid, at: Ts, data: Pump },
    Dose { id: Uuid, at: Ts, data: Dose },
    Temperature { id: Uuid, at: Ts, data: Temperature },
    Bath { id: Uuid, at: Ts, data: Bath },
    Measurement { id: Uuid, at: Ts, data: Measurement },
    Appointment { id: Uuid, at: Ts, data: Appointment },
    TestResult { id: Uuid, at: Ts, data: TestResult },
    Document { id: Uuid, at: Ts, data: Document },
    StashAdjustment { id: Uuid, at: Ts, data: Adjustment },
}

impl Entry {
    fn key(&self) -> (Ts, Uuid) {
        match self {
            Entry::Diaper { at, id, .. }
            | Entry::Feed { at, id, .. }
            | Entry::Sleep { at, id, .. }
            | Entry::Pump { at, id, .. }
            | Entry::Dose { at, id, .. }
            | Entry::Temperature { at, id, .. }
            | Entry::Bath { at, id, .. }
            | Entry::Measurement { at, id, .. }
            | Entry::Appointment { at, id, .. }
            | Entry::TestResult { at, id, .. }
            | Entry::Document { at, id, .. }
            | Entry::StashAdjustment { at, id, .. } => (*at, *id),
        }
    }
}

/// Everything logged for a child, newest first, pumps included (they belong
/// to the household).
#[utoipa::path(operation_id = "timeline_timeline", get, path = "/api/v1/children/{id}/timeline", params(("id" = Uuid, Path), PageQuery),
    security(("session" = [])), responses((status = 200, body = Page<Entry>), (status = 404, body = ErrorBody)))]
pub async fn timeline(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Page<Entry>>, AppError> {
    get_child(&state, id).await?;
    let (p, limit, before) = (&state.pool, q.limit(), q.before()?);
    // Each type's newest `limit` before the cursor; the merged top `limit` is
    // then exactly the next page.
    let c = Some(id);
    let (diapers, feeds, sleeps, pumps, doses, temps, baths, sizes, visits, results, docs, stash) =
        tokio::try_join!(
            db::diapers::page(p, id, q.from, q.to, before, limit),
            g::page::<Feed>(p, c, q.from, q.to, before, limit),
            g::page::<Sleep>(p, c, q.from, q.to, before, limit),
            g::page::<Pump>(p, None, q.from, q.to, before, limit),
            g::page::<Dose>(p, c, q.from, q.to, before, limit),
            g::page::<Temperature>(p, c, q.from, q.to, before, limit),
            g::page::<Bath>(p, c, q.from, q.to, before, limit),
            g::page::<Measurement>(p, c, q.from, q.to, before, limit),
            g::page::<Appointment>(p, c, q.from, q.to, before, limit),
            g::page::<TestResult>(p, c, q.from, q.to, before, limit),
            g::page::<Document>(p, c, q.from, q.to, before, limit),
            g::page::<Adjustment>(p, None, q.from, q.to, before, limit),
        )?;
    let mut items: Vec<Entry> = diapers
        .into_iter()
        .map(|d| Entry::Diaper {
            id: d.id,
            at: d.at,
            data: d,
        })
        .chain(feeds.into_iter().map(|f| Entry::Feed {
            id: f.id,
            at: f.at(),
            data: f,
        }))
        .chain(sleeps.into_iter().map(|s| Entry::Sleep {
            id: s.id,
            at: s.at(),
            data: s,
        }))
        .chain(pumps.into_iter().map(|x| Entry::Pump {
            id: x.id,
            at: x.at(),
            data: x,
        }))
        .chain(doses.into_iter().map(|x| Entry::Dose {
            id: x.id,
            at: x.at(),
            data: x,
        }))
        .chain(temps.into_iter().map(|x| Entry::Temperature {
            id: x.id,
            at: x.at(),
            data: x,
        }))
        .chain(baths.into_iter().map(|x| Entry::Bath {
            id: x.id,
            at: x.at(),
            data: x,
        }))
        .chain(sizes.into_iter().map(|x| Entry::Measurement {
            id: x.id,
            at: x.at(),
            data: x,
        }))
        .chain(visits.into_iter().map(|x| Entry::Appointment {
            id: x.id,
            at: x.at(),
            data: x,
        }))
        .chain(results.into_iter().map(|x| Entry::TestResult {
            id: x.id,
            at: x.at(),
            data: x,
        }))
        .chain(docs.into_iter().map(|x| Entry::Document {
            id: x.id,
            at: x.at(),
            data: x,
        }))
        .chain(stash.into_iter().map(|x| Entry::StashAdjustment {
            id: x.id,
            at: x.at(),
            data: x,
        }))
        .collect();
    items.sort_by_key(|e| std::cmp::Reverse(e.key()));
    items.truncate(limit as usize);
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
    Feed {
        id: Uuid,
        deleted_at: Ts,
        data: Feed,
    },
    Sleep {
        id: Uuid,
        deleted_at: Ts,
        data: Sleep,
    },
    Pump {
        id: Uuid,
        deleted_at: Ts,
        data: Pump,
    },
    Dose {
        id: Uuid,
        deleted_at: Ts,
        data: Dose,
    },
    Temperature {
        id: Uuid,
        deleted_at: Ts,
        data: Temperature,
    },
    Bath {
        id: Uuid,
        deleted_at: Ts,
        data: Bath,
    },
    Measurement {
        id: Uuid,
        deleted_at: Ts,
        data: Measurement,
    },
    Appointment {
        id: Uuid,
        deleted_at: Ts,
        data: Appointment,
    },
    TestResult {
        id: Uuid,
        deleted_at: Ts,
        data: TestResult,
    },
    Document {
        id: Uuid,
        deleted_at: Ts,
        data: Document,
    },
    StashAdjustment {
        id: Uuid,
        deleted_at: Ts,
        data: Adjustment,
    },
}

impl Deleted {
    fn deleted_at(&self) -> Ts {
        match self {
            Deleted::Diaper { deleted_at, .. }
            | Deleted::Feed { deleted_at, .. }
            | Deleted::Sleep { deleted_at, .. }
            | Deleted::Pump { deleted_at, .. }
            | Deleted::Dose { deleted_at, .. }
            | Deleted::Temperature { deleted_at, .. }
            | Deleted::Bath { deleted_at, .. }
            | Deleted::Measurement { deleted_at, .. }
            | Deleted::Appointment { deleted_at, .. }
            | Deleted::TestResult { deleted_at, .. }
            | Deleted::Document { deleted_at, .. }
            | Deleted::StashAdjustment { deleted_at, .. } => *deleted_at,
        }
    }
}

fn gone<R: Record>(r: &R) -> Ts {
    r.deleted_at().expect("trash rows are deleted")
}

/// Recently deleted: everything deleted in the last 30 days, newest first.
#[utoipa::path(operation_id = "timeline_trash", get, path = "/api/v1/trash", security(("session" = [])), responses((status = 200, body = Vec<Deleted>)))]
pub async fn trash(State(state): State<AppState>) -> Result<Json<Vec<Deleted>>, AppError> {
    let p = &state.pool;
    let (diapers, feeds, sleeps, pumps, doses, temps, baths, sizes, visits, results, docs, stash) =
        tokio::try_join!(
            db::diapers::trash(p, TRASH_DAYS),
            g::trash::<Feed>(p, TRASH_DAYS),
            g::trash::<Sleep>(p, TRASH_DAYS),
            g::trash::<Pump>(p, TRASH_DAYS),
            g::trash::<Dose>(p, TRASH_DAYS),
            g::trash::<Temperature>(p, TRASH_DAYS),
            g::trash::<Bath>(p, TRASH_DAYS),
            g::trash::<Measurement>(p, TRASH_DAYS),
            g::trash::<Appointment>(p, TRASH_DAYS),
            g::trash::<TestResult>(p, TRASH_DAYS),
            g::trash::<Document>(p, TRASH_DAYS),
            g::trash::<Adjustment>(p, TRASH_DAYS),
        )?;
    let mut items: Vec<Deleted> = diapers
        .into_iter()
        .map(|d| Deleted::Diaper {
            id: d.id,
            deleted_at: d.deleted_at.expect("deleted"),
            data: d,
        })
        .chain(feeds.into_iter().map(|f| Deleted::Feed {
            id: f.id,
            deleted_at: gone(&f),
            data: f,
        }))
        .chain(sleeps.into_iter().map(|s| Deleted::Sleep {
            id: s.id,
            deleted_at: gone(&s),
            data: s,
        }))
        .chain(pumps.into_iter().map(|x| Deleted::Pump {
            id: x.id,
            deleted_at: gone(&x),
            data: x,
        }))
        .chain(doses.into_iter().map(|x| Deleted::Dose {
            id: x.id,
            deleted_at: gone(&x),
            data: x,
        }))
        .chain(temps.into_iter().map(|x| Deleted::Temperature {
            id: x.id,
            deleted_at: gone(&x),
            data: x,
        }))
        .chain(baths.into_iter().map(|x| Deleted::Bath {
            id: x.id,
            deleted_at: gone(&x),
            data: x,
        }))
        .chain(sizes.into_iter().map(|x| Deleted::Measurement {
            id: x.id,
            deleted_at: gone(&x),
            data: x,
        }))
        .chain(visits.into_iter().map(|x| Deleted::Appointment {
            id: x.id,
            deleted_at: gone(&x),
            data: x,
        }))
        .chain(results.into_iter().map(|x| Deleted::TestResult {
            id: x.id,
            deleted_at: gone(&x),
            data: x,
        }))
        .chain(docs.into_iter().map(|x| Deleted::Document {
            id: x.id,
            deleted_at: gone(&x),
            data: x,
        }))
        .chain(stash.into_iter().map(|x| Deleted::StashAdjustment {
            id: x.id,
            deleted_at: gone(&x),
            data: x,
        }))
        .collect();
    items.sort_by_key(|d| std::cmp::Reverse(d.deleted_at()));
    Ok(Json(items))
}
