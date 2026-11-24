//! Queries, one module per table.

pub mod audit;
pub mod sessions;
pub mod throttle;
pub mod users;

/// `timestamptz` as JSON: RFC 3339 strings.
pub type Ts = jiff::Timestamp;

pub(crate) fn ts(t: jiff_sqlx::Timestamp) -> Ts {
    t.to_jiff()
}
