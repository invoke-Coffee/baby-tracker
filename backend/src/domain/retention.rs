//! How long deleted records stay restorable.

use jiff::{SignedDuration, Timestamp};

pub const TRASH_DAYS: i64 = 30;

/// A record deleted at `deleted_at` is purged once `now` is past this.
pub fn purge_after(deleted_at: Timestamp) -> Timestamp {
    deleted_at + SignedDuration::from_hours(24 * TRASH_DAYS)
}

pub fn is_purgeable(deleted_at: Option<Timestamp>, now: Timestamp) -> bool {
    deleted_at.is_some_and(|d| now > purge_after(d))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    #[test]
    fn purge_selection() {
        let now = ts("2026-12-31T12:00:00Z");
        assert!(!is_purgeable(None, now), "live records stay");
        assert!(
            !is_purgeable(Some(ts("2026-12-30T12:00:00Z")), now),
            "recently deleted stays"
        );
        assert!(
            !is_purgeable(Some(ts("2026-12-01T12:00:00Z")), now),
            "exactly 30 days stays"
        );
        assert!(
            is_purgeable(Some(ts("2026-12-01T11:59:59Z")), now),
            "over 30 days goes"
        );
    }
}
