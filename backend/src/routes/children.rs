use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{
    AppState,
    auth::CurrentUser,
    db::{
        self, Ts,
        baths::Bath,
        children::{Child, Sex},
        diapers::Diaper,
        feeds::Feed,
        medications::Medication,
        present,
        pumps::Pump,
        sleeps::SleepKind,
        temperatures::Temperature,
    },
    domain::{
        feeding::{self, Side},
        meds,
    },
    error::{AppError, ErrorBody, invalid},
    extract::{ApiJson, ClientIp},
};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateChild {
    pub name: String,
    pub born_at: Ts,
    pub gestational_age_days: Option<i32>,
    pub sex: Sex,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateChild {
    pub name: Option<String>,
    pub born_at: Option<Ts>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>)]
    pub gestational_age_days: Option<Option<i32>>,
    pub sex: Option<Sex>,
}

fn check(name: Option<&str>, born_at: Option<Ts>, ga: Option<i32>) -> Result<(), AppError> {
    if let Some(n) = name
        && (n.trim().is_empty() || n.chars().count() > 100)
    {
        return Err(invalid("name", "1-100 characters"));
    }
    if let Some(b) = born_at
        && b > Ts::now()
    {
        return Err(invalid("born_at", "can't be in the future"));
    }
    if let Some(g) = ga
        && !(154..=315).contains(&g)
    {
        return Err(invalid("gestational_age_days", "between 22 and 45 weeks"));
    }
    Ok(())
}

pub async fn get_child(state: &AppState, id: Uuid) -> Result<Child, AppError> {
    db::children::get(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)
}

/// The household's children, oldest first.
#[utoipa::path(operation_id = "children_list", get, path = "/api/v1/children", security(("session" = [])), responses((status = 200, body = Vec<Child>)))]
pub async fn list(State(state): State<AppState>) -> Result<Json<Vec<Child>>, AppError> {
    Ok(Json(db::children::list(&state.pool).await?))
}

/// Add a child (admins only).
#[utoipa::path(operation_id = "children_create", post, path = "/api/v1/children", request_body = CreateChild, security(("session" = [])), responses(
    (status = 201, body = Child), (status = 403, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    ApiJson(b): ApiJson<CreateChild>,
) -> Result<(StatusCode, Json<Child>), AppError> {
    me.require_admin()?;
    check(Some(&b.name), Some(b.born_at), b.gestational_age_days)?;
    let mut tx = state.pool.begin().await?;
    let child = db::children::create(
        &mut *tx,
        b.name.trim(),
        b.born_at,
        b.gestational_age_days,
        b.sex,
    )
    .await?;
    db::audit::log(
        &mut *tx,
        Some(me.user.id),
        Some(ip),
        "child_created",
        json!({ "child_id": child.id }),
    )
    .await?;
    sqlx::query("SELECT pg_notify('changes', $1)")
        .bind(json!({ "type": "child.created", "child_id": child.id, "id": child.id }).to_string())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(child)))
}

#[utoipa::path(operation_id = "children_get", get, path = "/api/v1/children/{id}", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Child), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Child>, AppError> {
    Ok(Json(get_child(&state, id).await?))
}

/// Edit a child (admins only).
#[utoipa::path(operation_id = "children_update", patch, path = "/api/v1/children/{id}", params(("id" = Uuid, Path)), request_body = UpdateChild,
    security(("session" = [])), responses((status = 200, body = Child), (status = 403, body = ErrorBody),
    (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    Path(id): Path<Uuid>,
    ApiJson(b): ApiJson<UpdateChild>,
) -> Result<Json<Child>, AppError> {
    me.require_admin()?;
    check(
        b.name.as_deref(),
        b.born_at,
        b.gestational_age_days.flatten(),
    )?;
    let mut tx = state.pool.begin().await?;
    // The birth can't move after anything already logged for the child.
    if let Some(born) = b.born_at {
        let first: Option<Ts> = sqlx::query_scalar(
            "SELECT min(t) FROM (
               SELECT min(at) AS t FROM diapers WHERE child_id = $1
               UNION ALL SELECT min(started_at) FROM feeds WHERE child_id = $1
               UNION ALL SELECT min(started_at) FROM sleeps WHERE child_id = $1
               UNION ALL SELECT min(bathed_at) FROM baths WHERE child_id = $1
               UNION ALL SELECT min(taken_at) FROM temperatures WHERE child_id = $1
               UNION ALL SELECT min(given_at) FROM medication_doses WHERE child_id = $1
               UNION ALL SELECT min(measured_at) FROM measurements WHERE child_id = $1
               UNION ALL SELECT min(taken_at) FROM test_results WHERE child_id = $1
             ) x",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if first.is_some_and(|f| f.0 < born.0 - jiff::SignedDuration::from_mins(5)) {
            return Err(invalid(
                "born_at",
                "something is already logged before that time",
            ));
        }
    }
    let child = db::children::update(
        &mut *tx,
        id,
        b.name.as_deref().map(str::trim),
        b.born_at,
        b.gestational_age_days,
        b.sex,
    )
    .await?
    .ok_or(AppError::NotFound)?;
    db::audit::log(
        &mut *tx,
        Some(me.user.id),
        Some(ip),
        "child_changed",
        json!({ "child_id": id }),
    )
    .await?;
    sqlx::query("SELECT pg_notify('changes', $1)")
        .bind(json!({ "type": "child.updated", "child_id": id, "id": id }).to_string())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(child))
}

/// What a running timer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum TimerType {
    Sleep,
    Feed,
    Pump,
}

/// One row of the timer banner.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ActiveTimer {
    #[serde(rename = "type")]
    pub kind: TimerType,
    pub id: Uuid,
    pub started_at: Ts,
    pub started_by: Uuid,
    /// Running longer than the household limit: show "Still going?".
    pub overdue: bool,
    pub limit_minutes: i32,
    /// Feed: the side being fed, or `null` while paused.
    pub side: Option<Side>,
    /// Sleep: nap or night.
    pub sleep_kind: Option<SleepKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum SleepState {
    Asleep,
    Awake,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SleepStatus {
    pub state: SleepState,
    /// When the current sleep started, or the last one ended; `null` if none yet.
    pub since: Option<Ts>,
}

/// The home status strip and timer banner.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Status {
    /// Time since the last feed counts from its start. Its kind is the feed
    /// sheet's default.
    pub last_feed: Option<Feed>,
    /// The bottle form starts with this bottle's milk and amounts.
    pub last_bottle: Option<Feed>,
    /// The side to start the next breast feed on.
    pub suggested_side: Option<Side>,
    pub sleep: SleepStatus,
    pub last_diaper: Option<Diaper>,
    /// Running timers: this child's sleep and feed, and everyone's pumps.
    pub active_timers: Vec<ActiveTimer>,
    /// Amounts of recent bottles, most used first.
    pub bottle_presets_ml: Vec<i32>,
    /// The child's current medicines (empty when the feature is off).
    pub medications: Vec<MedStatus>,
    pub last_temperature: Option<Temperature>,
    /// The household's milk stash in ml; left out when the stash or pumping is off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milk_stash_ml: Option<i64>,
    /// The household's latest pump, running or finished; `null` when pumping
    /// is off or nobody has pumped yet.
    pub last_pump: Option<Pump>,
    /// The child's latest bath; `null` when baths are off or none is logged.
    pub last_bath: Option<Bath>,
}

/// A medicine on the status strip and in the Meds sheet.
#[derive(Serialize, utoipa::ToSchema)]
pub struct MedStatus {
    pub medication: Medication,
    pub last_given_at: Option<Ts>,
    /// When the limits allow the next dose; `null` if allowed now.
    pub next_allowed_at: Option<Ts>,
    /// Daily medicines: given on today's local date.
    pub given_today: bool,
}

fn overdue(started_at: Ts, limit_minutes: i32) -> bool {
    (jiff::Timestamp::now() - started_at.0).as_mins() >= i64::from(limit_minutes)
}

#[utoipa::path(operation_id = "children_status", get, path = "/api/v1/children/{id}/status", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Status), (status = 404, body = ErrorBody)))]
pub async fn status(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Status>, AppError> {
    get_child(&state, id).await?;
    let p = &state.pool;
    let settings = db::settings::get(p).await?;
    let limits = &settings.timer_limits_minutes;
    // A running sleep can be older than a finished one (a backdated start),
    // so look it up directly rather than taking the latest.
    let running_sleep = db::sleeps::running(p, id).await?;
    let mut timers = vec![];
    if let Some(s) = running_sleep.as_ref() {
        let limit = match s.kind {
            SleepKind::Nap => limits.nap,
            SleepKind::Night => limits.night,
        };
        timers.push(ActiveTimer {
            kind: TimerType::Sleep,
            id: s.id,
            started_at: s.started_at,
            started_by: s.created_by,
            overdue: overdue(s.started_at, limit),
            limit_minutes: limit,
            side: None,
            sleep_kind: Some(s.kind),
        });
    }
    if let Some(f) = db::feeds::running(p, id).await? {
        timers.push(ActiveTimer {
            kind: TimerType::Feed,
            id: f.id,
            started_at: f.started_at,
            started_by: f.created_by,
            overdue: overdue(f.started_at, limits.feed),
            limit_minutes: limits.feed,
            side: feeding::current_side(&f.segments),
            sleep_kind: None,
        });
    }
    for pump in db::pumps::running(p).await? {
        timers.push(ActiveTimer {
            kind: TimerType::Pump,
            id: pump.id,
            started_at: pump.started_at,
            started_by: pump.pumped_by,
            overdue: overdue(pump.started_at, limits.pump),
            limit_minutes: limits.pump,
            side: None,
            sleep_kind: None,
        });
    }
    let sleep = match &running_sleep {
        Some(s) => SleepStatus {
            state: SleepState::Asleep,
            since: Some(s.started_at),
        },
        None => SleepStatus {
            state: SleepState::Awake,
            since: db::sleeps::last_woke(p, id).await?,
        },
    };
    let suggested_side = db::feeds::last_breast(p, id)
        .await?
        .and_then(|f| feeding::suggest(settings.side_suggestion, &f.segments));
    Ok(Json(Status {
        last_feed: db::feeds::latest(p, id).await?,
        last_bottle: db::feeds::last_bottle(p, id).await?,
        suggested_side,
        sleep,
        last_diaper: db::diapers::latest(p, id).await?,
        active_timers: timers,
        bottle_presets_ml: db::feeds::bottle_presets(p, id).await?,
        medications: if settings.features.medications {
            med_status(p, id, &settings.tz()).await?
        } else {
            vec![]
        },
        last_temperature: db::temperatures::latest(p, id).await?,
        milk_stash_ml: if settings.features.milk_stash && settings.features.pumping {
            Some(db::stash::total(p).await?)
        } else {
            None
        },
        last_pump: if settings.features.pumping {
            db::pumps::latest(p).await?
        } else {
            None
        },
        last_bath: if settings.features.baths {
            db::baths::latest(p, id).await?
        } else {
            None
        },
    }))
}

async fn med_status(
    p: &sqlx::PgPool,
    child: Uuid,
    tz: &jiff::tz::TimeZone,
) -> Result<Vec<MedStatus>, AppError> {
    let now = jiff::Timestamp::now();
    let mut out = vec![];
    for m in db::medications::list(p, child, false).await? {
        let doses: Vec<jiff::Timestamp> = db::medications::recent_times(p, m.id, None)
            .await?
            .into_iter()
            .map(|t| t.0)
            .collect();
        out.push(MedStatus {
            last_given_at: doses.first().copied().map(Ts),
            next_allowed_at: meds::next_allowed(&m.limits(), &doses, now).map(Ts),
            given_today: meds::given_today(&doses, tz, now),
            medication: m,
        });
    }
    Ok(out)
}
