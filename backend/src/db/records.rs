//! What every care record write does in its transaction: a history row for
//! edits, deletes and restores, and a change event that fires on commit.

use serde::Serialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
pub enum Op {
    Created,
    Updated,
    Deleted,
    Restored,
}

impl Op {
    fn event(self) -> &'static str {
        match self {
            Op::Created => "created",
            Op::Updated => "updated",
            Op::Deleted => "deleted",
            Op::Restored => "restored",
        }
    }
    fn history(self) -> Option<&'static str> {
        match self {
            Op::Created => None,
            Op::Updated => Some("update"),
            Op::Deleted => Some("delete"),
            Op::Restored => Some("restore"),
        }
    }
}

/// One write to a care record, as `written` records it.
pub struct Change<'a, T> {
    /// Event prefix, e.g. `diaper`.
    pub kind: &'a str,
    pub table: &'a str,
    pub op: Op,
    pub by: Uuid,
    pub child_id: Option<Uuid>,
    pub id: Uuid,
    pub before: Option<&'a T>,
    pub after: Option<&'a T>,
}

/// Write the history row (not for creates) and `pg_notify('changes', …)`.
/// Postgres delivers the notification only if the transaction commits.
pub async fn written<T: Serialize>(tx: &mut PgConnection, c: Change<'_, T>) -> sqlx::Result<()> {
    if let Some(operation) = c.op.history() {
        let before = serde_json::to_value(c.before).unwrap_or(Value::Null);
        let after = c
            .after
            .map(|a| serde_json::to_value(a).unwrap_or(Value::Null));
        sqlx::query(
            "INSERT INTO record_history (changed_by, table_name, record_id, operation, before, after)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(c.by)
        .bind(c.table)
        .bind(c.id)
        .bind(operation)
        .bind(before)
        .bind(after)
        .execute(&mut *tx)
        .await?;
    }
    notify(tx, c.kind, c.op, c.child_id, c.id).await
}

/// Only the change event, for timer actions (start is a create; stop, switch,
/// pause and resume are part of running the timer, not edits, so no history).
pub async fn notify(
    tx: &mut PgConnection,
    kind: &str,
    op: Op,
    child_id: Option<Uuid>,
    id: Uuid,
) -> sqlx::Result<()> {
    let event = json!({ "type": format!("{kind}.{}", op.event()), "child_id": child_id, "id": id });
    sqlx::query("SELECT pg_notify('changes', $1)")
        .bind(event.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(())
}
