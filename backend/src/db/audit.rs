use std::net::IpAddr;

use ipnetwork::IpNetwork;
use serde_json::Value;
use sqlx::PgExecutor;
use uuid::Uuid;

/// Append one audit row. Never put passwords, tokens or health details in `details`.
pub async fn log(
    db: impl PgExecutor<'_>,
    user_id: Option<Uuid>,
    ip: Option<IpAddr>,
    action: &str,
    details: Value,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO audit_log (user_id, ip, action, details) VALUES ($1, $2, $3, $4)")
        .bind(user_id)
        .bind(ip.map(IpNetwork::from))
        .bind(action)
        .bind(details)
        .execute(db)
        .await?;
    Ok(())
}
