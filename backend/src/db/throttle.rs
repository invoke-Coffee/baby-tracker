use sqlx::PgExecutor;

/// Failures so far and seconds since the last one, for a lower-cased name.
pub async fn get(db: impl PgExecutor<'_>, username: &str) -> sqlx::Result<Option<(i32, f64)>> {
    sqlx::query_as(
        "SELECT failures, extract(epoch FROM now() - last_failure_at)::float8
         FROM login_throttle WHERE username = $1",
    )
    .bind(username)
    .fetch_optional(db)
    .await
}

pub async fn record_failure(db: impl PgExecutor<'_>, username: &str) -> sqlx::Result<i32> {
    sqlx::query_scalar(
        "INSERT INTO login_throttle (username, failures, last_failure_at) VALUES ($1, 1, now())
         ON CONFLICT (username) DO UPDATE
           SET failures = login_throttle.failures + 1, last_failure_at = now()
         RETURNING failures",
    )
    .bind(username)
    .fetch_one(db)
    .await
}

pub async fn reset(db: impl PgExecutor<'_>, username: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM login_throttle WHERE username = $1")
        .bind(username)
        .execute(db)
        .await?;
    Ok(())
}

/// Forget counters idle for a day (the delay has long since passed).
pub async fn purge_old(db: impl PgExecutor<'_>) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("DELETE FROM login_throttle WHERE last_failure_at < now() - interval '1 day'")
            .execute(db)
            .await?
            .rows_affected(),
    )
}
