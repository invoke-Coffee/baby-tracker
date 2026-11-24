//! The parts of a care record that are the same for every table: read, lock,
//! soft delete, restore, list, trash, purge, and the history/event bookkeeping.
//! Each record type implements [`Record`]; its own module adds create and edit.
//! (Diapers predate this and keep their own copy.)

use serde::Serialize;
use sqlx::{FromRow, PgConnection, PgExecutor, postgres::PgRow};
use uuid::Uuid;

use super::{
    Ts,
    records::{self, Change, Op},
};

/// The outcome of a create or a timer start.
pub enum Created<R> {
    New(R),
    /// The id was already used; this is the stored record.
    Existing(R),
    /// A timer of this type is already running. The insert failed, so the
    /// caller rolls back and reads the running one.
    Running,
}

pub enum Stopped<R> {
    Done(R),
    NotFound,
    /// `ended_at` is before the start.
    TooEarly,
}

pub enum Edit<R> {
    Done(R),
    NotFound,
    Conflict(R),
    Invalid(&'static str, &'static str),
}

pub trait Record: for<'r> FromRow<'r, PgRow> + Serialize + Clone + Send + Unpin + 'static {
    /// Table name; also used in SQL, so a constant, never input.
    const TABLE: &'static str;
    /// Event prefix, e.g. `sleep` gives `sleep.updated`.
    const KIND: &'static str;
    const COLS: &'static str;
    /// The time a record sorts by in lists and the timeline.
    const AT: &'static str;
    /// `child_id` for child records; household records have none.
    const CHILD: Option<&'static str>;

    fn id(&self) -> Uuid;
    fn child_id(&self) -> Option<Uuid>;
    fn at(&self) -> Ts;
    fn deleted_at(&self) -> Option<Ts>;
    fn updated_at(&self) -> Ts;
}

pub async fn get<R: Record>(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<R>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM {} WHERE id = $1",
        R::COLS,
        R::TABLE
    )))
    .bind(id)
    .fetch_optional(db)
    .await
}

/// The record, locked for the rest of the transaction.
pub async fn lock<R: Record>(tx: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<R>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM {} WHERE id = $1 FOR UPDATE",
        R::COLS,
        R::TABLE
    )))
    .bind(id)
    .fetch_optional(tx)
    .await
}

/// A live (not deleted) record, locked.
pub async fn lock_live<R: Record>(tx: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<R>> {
    Ok(lock::<R>(tx, id)
        .await?
        .filter(|r| r.deleted_at().is_none()))
}

/// Write the history row and the change event for one write.
pub async fn log<R: Record>(
    tx: &mut PgConnection,
    op: Op,
    by: Uuid,
    before: Option<&R>,
    after: &R,
) -> sqlx::Result<()> {
    records::written(
        tx,
        Change {
            kind: R::KIND,
            table: R::TABLE,
            op,
            by,
            child_id: after.child_id(),
            id: after.id(),
            before,
            after: Some(after),
        },
    )
    .await
}

/// Soft delete. `None` if there's no such record; deleting twice is a no-op.
pub async fn delete<R: Record>(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<()>> {
    let Some(before) = lock::<R>(tx, id).await? else {
        return Ok(None);
    };
    if before.deleted_at().is_some() {
        return Ok(Some(()));
    }
    let after: R = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE {} SET deleted_at = now(), updated_at = now() WHERE id = $1 RETURNING {}",
        R::TABLE,
        R::COLS
    )))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    log(tx, Op::Deleted, by, Some(&before), &after).await?;
    Ok(Some(()))
}

pub enum Restored<R> {
    Done(R),
    NotFound,
    /// Restoring would make a second running timer.
    TimerRunning,
}

/// Undo a soft delete. Restoring a live record returns it unchanged.
pub async fn restore<R: Record>(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
) -> sqlx::Result<Restored<R>> {
    let Some(before) = lock::<R>(tx, id).await? else {
        return Ok(Restored::NotFound);
    };
    if before.deleted_at().is_none() {
        return Ok(Restored::Done(before));
    }
    let res = sqlx::query_as::<_, R>(sqlx::AssertSqlSafe(format!(
        "UPDATE {} SET deleted_at = NULL, updated_at = now() WHERE id = $1 RETURNING {}",
        R::TABLE,
        R::COLS
    )))
    .bind(id)
    .fetch_one(&mut *tx)
    .await;
    let after = match res {
        Err(e) if is_running_violation(&e) => return Ok(Restored::TimerRunning),
        r => r?,
    };
    log(tx, Op::Restored, by, Some(&before), &after).await?;
    Ok(Restored::Done(after))
}

/// A unique violation on one of the `one_running_*` indexes.
pub fn is_running_violation(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505")
        && d.constraint().is_some_and(|c| c.starts_with("one_running_")))
}

/// Live records, newest first, before the `(at, id)` cursor. `child` is
/// required for child records and ignored for household ones.
pub async fn page<R: Record>(
    db: impl PgExecutor<'_>,
    child: Option<Uuid>,
    from: Option<Ts>,
    to: Option<Ts>,
    before: Option<(Ts, Uuid)>,
    limit: i64,
) -> sqlx::Result<Vec<R>> {
    let at = R::AT;
    let scope = match R::CHILD {
        Some(c) => format!("{c} = $1"),
        None => "$1::uuid IS NULL OR true".into(),
    };
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {cols} FROM {table}
         WHERE ({scope}) AND deleted_at IS NULL
           AND ($2::timestamptz IS NULL OR {at} >= $2)
           AND ($3::timestamptz IS NULL OR {at} < $3)
           AND ($4::timestamptz IS NULL OR ({at}, id) < ($4, $5))
         ORDER BY {at} DESC, id DESC LIMIT $6",
        cols = R::COLS,
        table = R::TABLE,
    )))
    .bind(child)
    .bind(from)
    .bind(to)
    .bind(before.map(|b| b.0))
    .bind(before.map(|b| b.1))
    .bind(limit)
    .fetch_all(db)
    .await
}

/// Deleted within the trash window, most recent first.
pub async fn trash<R: Record>(db: impl PgExecutor<'_>, days: i64) -> sqlx::Result<Vec<R>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM {}
         WHERE deleted_at IS NOT NULL AND deleted_at > now() - make_interval(days => $1::int)
         ORDER BY deleted_at DESC",
        R::COLS,
        R::TABLE
    )))
    .bind(days)
    .fetch_all(db)
    .await
}

/// Remove for good what was deleted more than `days` ago.
pub async fn purge<R: Record>(db: impl PgExecutor<'_>, days: i64) -> sqlx::Result<u64> {
    Ok(sqlx::query(sqlx::AssertSqlSafe(format!(
        "DELETE FROM {} WHERE deleted_at < now() - make_interval(days => $1::int)",
        R::TABLE
    )))
    .bind(days)
    .execute(db)
    .await?
    .rows_affected())
}

/// The no-op check every edit makes: did anything but bookkeeping change?
pub fn unchanged<R: Serialize>(before: &R, proposed: &R) -> bool {
    let (b, p) = (
        serde_json::to_value(before).unwrap(),
        serde_json::to_value(proposed).unwrap(),
    );
    crate::domain::history::changed_fields(&b, &p).is_empty()
}
