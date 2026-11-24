//! Medicine limits. The app only applies the limits the parents entered: a
//! minimum gap between doses and a most-per-24-hours. They give warnings,
//! never blocks, and the app never suggests a dose. Times are instants, so
//! a gap is real elapsed time whatever the clocks do; "today" is the
//! household's local day.

use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default)]
pub struct Limits {
    pub min_gap_minutes: Option<i32>,
    pub max_per_day: Option<i32>,
}

const DAY: SignedDuration = SignedDuration::from_hours(24);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Warning {
    /// Another dose is closer than the minimum gap.
    TooSoon {
        min_gap_minutes: i32,
        /// Minutes between this dose and the nearest other one.
        minutes_apart: i64,
    },
    /// Some 24 hours around this dose hold more than the limit.
    OverDailyLimit { max_per_day: i32, doses_in_24h: i32 },
}

fn gap(l: &Limits) -> Option<SignedDuration> {
    l.min_gap_minutes
        .map(|m| SignedDuration::from_mins(m as i64))
}

/// Warnings for a dose at `at`, given the medicine's other (live) doses.
pub fn warnings(l: &Limits, at: Timestamp, others: &[Timestamp]) -> Vec<Warning> {
    let mut out = vec![];
    if let (Some(g), Some(m)) = (gap(l), l.min_gap_minutes) {
        let nearest = others.iter().map(|t| (at - *t).abs()).min();
        if let Some(d) = nearest.filter(|d| *d < g) {
            out.push(Warning::TooSoon {
                min_gap_minutes: m,
                minutes_apart: d.as_mins(),
            });
        }
    }
    if let Some(max) = l.max_per_day {
        // Every 24-hour window holding `at` starts at a dose in [at - 24h, at].
        let mut all: Vec<Timestamp> = others.to_vec();
        all.push(at);
        let worst = all
            .iter()
            .filter(|s| **s <= at && at - **s < DAY)
            .map(|s| all.iter().filter(|t| **t >= *s && **t - *s < DAY).count() as i32)
            .max()
            .unwrap_or(1);
        if worst > max {
            out.push(Warning::OverDailyLimit {
                max_per_day: max,
                doses_in_24h: worst,
            });
        }
    }
    out
}

/// When the next dose is allowed, or `None` if it's allowed now. `doses` are
/// the live doses, any order.
pub fn next_allowed(l: &Limits, doses: &[Timestamp], now: Timestamp) -> Option<Timestamp> {
    let mut past: Vec<Timestamp> = doses.iter().copied().filter(|t| *t <= now).collect();
    past.sort_unstable_by(|a, b| b.cmp(a)); // newest first
    let mut next: Option<Timestamp> = None;
    if let (Some(g), Some(last)) = (gap(l), past.first()) {
        next = Some(*last + g);
    }
    if let Some(max) = l.max_per_day.map(|m| m as usize) {
        let recent: Vec<_> = past.iter().filter(|t| now - **t < DAY).collect();
        if recent.len() >= max {
            // Once the max-th newest dose is 24 hours old, there's room for one more.
            let t = *recent[max - 1] + DAY;
            next = Some(next.map_or(t, |n| n.max(t)));
        }
    }
    next.filter(|n| *n > now)
}

/// Whether a dose was given on the household's local day of `now`.
pub fn given_today(doses: &[Timestamp], tz: &TimeZone, now: Timestamp) -> bool {
    let today = now.to_zoned_datetime(tz.clone()).date();
    doses
        .iter()
        .any(|t| t.to_zoned_datetime(tz.clone()).date() == today)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }
    fn tz() -> TimeZone {
        TimeZone::get("America/Toronto").unwrap()
    }
    const GAP4: Limits = Limits {
        min_gap_minutes: Some(240),
        max_per_day: None,
    };

    #[test]
    fn next_allowed_across_midnight() {
        // 22:30 EST + 4 h = 02:30 the next day.
        let d = [ts("2026-11-25T03:30:00Z")];
        assert_eq!(
            next_allowed(&GAP4, &d, ts("2026-11-25T04:00:00Z")),
            Some(ts("2026-11-25T07:30:00Z"))
        );
        assert_eq!(
            next_allowed(&GAP4, &d, ts("2026-11-25T07:30:00Z")),
            None,
            "allowed exactly at the gap"
        );
    }

    #[test]
    fn next_allowed_across_the_dst_changes_is_real_time() {
        // Fall: 00:30 EDT + 4 h is 03:30 EST (three hours later on the wall clock).
        let d = [ts("2026-11-01T04:30:00Z")];
        let n = next_allowed(&GAP4, &d, ts("2026-11-01T05:00:00Z")).unwrap();
        assert_eq!(n, ts("2026-11-01T08:30:00Z"));
        assert_eq!(n.to_zoned_datetime(tz()).time().to_string(), "03:30:00");
        // Spring: 00:30 EST + 4 h is 05:30 EDT.
        let d = [ts("2026-03-08T05:30:00Z")];
        let n = next_allowed(&GAP4, &d, ts("2026-03-08T06:00:00Z")).unwrap();
        assert_eq!(n.to_zoned_datetime(tz()).time().to_string(), "05:30:00");
    }

    #[test]
    fn the_daily_limit_rolls() {
        let l = Limits {
            min_gap_minutes: None,
            max_per_day: Some(3),
        };
        let d = [
            ts("2026-11-24T08:00:00Z"),
            ts("2026-11-24T14:00:00Z"),
            ts("2026-11-24T20:00:00Z"),
        ];
        // Three in the last 24 h: the next is allowed once the oldest is 24 h old.
        assert_eq!(
            next_allowed(&l, &d, ts("2026-11-24T21:00:00Z")),
            Some(ts("2026-11-25T08:00:00Z"))
        );
        assert_eq!(next_allowed(&l, &d, ts("2026-11-25T08:00:00Z")), None);
        // Both limits: the later one wins.
        let both = Limits {
            min_gap_minutes: Some(720),
            max_per_day: Some(3),
        };
        assert_eq!(
            next_allowed(&both, &d, ts("2026-11-24T21:00:00Z")),
            Some(ts("2026-11-25T08:00:00Z"))
        );
        assert_eq!(
            next_allowed(&both, &d[..2], ts("2026-11-24T15:00:00Z")),
            Some(ts("2026-11-25T02:00:00Z"))
        );
        assert_eq!(
            next_allowed(&Limits::default(), &d, ts("2026-11-24T21:00:00Z")),
            None
        );
    }

    #[test]
    fn warnings_but_never_blocks() {
        let d = [ts("2026-11-24T08:00:00Z")];
        assert_eq!(warnings(&GAP4, ts("2026-11-24T12:00:00Z"), &d), vec![]);
        assert_eq!(
            warnings(&GAP4, ts("2026-11-24T11:00:00Z"), &d),
            vec![Warning::TooSoon {
                min_gap_minutes: 240,
                minutes_apart: 180
            }]
        );
        // A backdated dose too close to a later one warns too.
        assert_eq!(
            warnings(&GAP4, ts("2026-11-24T06:00:00Z"), &d),
            vec![Warning::TooSoon {
                min_gap_minutes: 240,
                minutes_apart: 120
            }]
        );
        let l = Limits {
            min_gap_minutes: None,
            max_per_day: Some(2),
        };
        let two = [ts("2026-11-24T08:00:00Z"), ts("2026-11-24T16:00:00Z")];
        assert_eq!(
            warnings(&l, ts("2026-11-25T07:00:00Z"), &two),
            vec![Warning::OverDailyLimit {
                max_per_day: 2,
                doses_in_24h: 3
            }]
        );
        assert_eq!(
            warnings(&l, ts("2026-11-25T08:00:00Z"), &two),
            vec![],
            "the first has rolled out"
        );
        // A dose backdated between two others counts the window after it too.
        let spread = [ts("2026-11-24T00:00:00Z"), ts("2026-11-24T23:00:00Z")];
        assert_eq!(warnings(&l, ts("2026-11-24T12:00:00Z"), &spread).len(), 1);
    }

    #[test]
    fn given_today_is_the_local_day() {
        // 23:30 EST on Nov 24 is Nov 25 in UTC, still "today" in Toronto.
        let d = [ts("2026-11-25T04:30:00Z")];
        assert!(given_today(&d, &tz(), ts("2026-11-25T04:45:00Z")));
        assert!(
            !given_today(&d, &tz(), ts("2026-11-25T05:00:00Z")),
            "midnight EST has passed"
        );
        // The 25-hour day: 00:30 EDT and 23:30 EST on Nov 1 are the same day.
        let d = [ts("2026-11-01T04:30:00Z")];
        assert!(given_today(&d, &tz(), ts("2026-11-02T04:30:00Z")));
        assert!(!given_today(&d, &tz(), ts("2026-11-02T05:00:00Z")));
    }
}
