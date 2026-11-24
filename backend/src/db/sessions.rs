use std::net::IpAddr;

use ipnetwork::IpNetwork;
use serde::Serialize;
use sqlx::{FromRow, PgExecutor, PgPool};
use uuid::Uuid;

use super::{Ts, ts, users::User};

pub async fn create(
    db: impl PgExecutor<'_>,
    id: &str,
    user_id: Uuid,
    days: i64,
    user_agent: Option<&str>,
    ip: IpAddr,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO sessions (id, user_id, expires_at, user_agent, ip)
         VALUES ($1, $2, now() + make_interval(days => $3::int), $4, $5)",
    )
    .bind(id)
    .bind(user_id)
    .bind(days)
    .bind(user_agent)
    .bind(IpNetwork::from(ip))
    .execute(db)
    .await?;
    Ok(())
}

/// The session's user if the session is live. Slides the expiry when it was
/// last used over a minute ago; the bool says whether it did.
pub async fn touch(pool: &PgPool, id: &str, days: i64) -> sqlx::Result<Option<(User, bool)>> {
    #[derive(FromRow)]
    struct Row {
        #[sqlx(flatten)]
        user: User,
        stale: bool,
    }
    let row: Option<Row> = sqlx::query_as(
        "SELECT u.id, u.username, u.display_name, u.email, u.is_admin,
                s.last_used_at < now() - interval '1 minute' AS stale
         FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.id = $1 AND s.expires_at > now()",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else { return Ok(None) };
    if row.stale {
        sqlx::query(
            "UPDATE sessions SET last_used_at = now(), expires_at = now() + make_interval(days => $2::int)
             WHERE id = $1",
        )
        .bind(id)
        .bind(days)
        .execute(pool)
        .await?;
    }
    Ok(Some((row.user, row.stale)))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SessionInfo {
    pub id: String,
    #[schema(value_type = String, format = DateTime)]
    pub created_at: Ts,
    #[schema(value_type = String, format = DateTime)]
    pub last_used_at: Ts,
    #[schema(value_type = String, format = DateTime)]
    pub expires_at: Ts,
    pub user_agent: Option<String>,
    pub ip: Option<String>,
    /// This is the session making the request.
    pub current: bool,
}

pub async fn list(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    current: &str,
) -> sqlx::Result<Vec<SessionInfo>> {
    #[derive(FromRow)]
    struct Row {
        id: String,
        created_at: jiff_sqlx::Timestamp,
        last_used_at: jiff_sqlx::Timestamp,
        expires_at: jiff_sqlx::Timestamp,
        user_agent: Option<String>,
        ip: Option<IpNetwork>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, created_at, last_used_at, expires_at, user_agent, ip FROM sessions
         WHERE user_id = $1 AND expires_at > now() ORDER BY last_used_at DESC",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| SessionInfo {
            current: r.id == current,
            id: r.id,
            created_at: ts(r.created_at),
            last_used_at: ts(r.last_used_at),
            expires_at: ts(r.expires_at),
            user_agent: r.user_agent,
            ip: r.ip.map(|n| n.ip().to_string()),
        })
        .collect())
}

pub async fn owner(db: impl PgExecutor<'_>, id: &str) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT user_id FROM sessions WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn delete(db: impl PgExecutor<'_>, id: &str) -> sqlx::Result<u64> {
    Ok(sqlx::query("DELETE FROM sessions WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?
        .rows_affected())
}

/// Ends every session of `user_id` except `keep` (if any).
pub async fn delete_others(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    keep: Option<&str>,
) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND id IS DISTINCT FROM $2")
            .bind(user_id)
            .bind(keep)
            .execute(db)
            .await?
            .rows_affected(),
    )
}

pub async fn purge_expired(db: impl PgExecutor<'_>) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("DELETE FROM sessions WHERE expires_at <= now()")
            .execute(db)
            .await?
            .rows_affected(),
    )
}
