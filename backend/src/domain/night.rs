//! Nap or night: a sleep is "night" if it *starts* inside the household's
//! night window, read on the wall clock in the household time zone. The window
//! may cross midnight (19:00 to 07:00, the default) or not (13:00 to 15:00).
//!
//! `migrations` and `db::sleeps::retag_all` do the same test in SQL; the
//! integration tests check the two agree.

use jiff::{Timestamp, civil::Time, tz::TimeZone};

/// Whether the wall-clock time `t` is inside `[start, end)`. Equal ends make an
/// empty window (everything is a nap).
pub fn in_window(t: Time, start: Time, end: Time) -> bool {
    if start <= end {
        t >= start && t < end
    } else {
        t >= start || t < end
    }
}

pub fn is_night(started_at: Timestamp, tz: &TimeZone, start: Time, end: Time) -> bool {
    in_window(started_at.to_zoned_datetime(tz.clone()).time(), start, end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::time;

    fn tz() -> TimeZone {
        TimeZone::get("America/Toronto").unwrap()
    }

    /// A Toronto wall-clock time on a given day, as a timestamp.
    fn at(date: &str, hm: &str) -> Timestamp {
        format!("{date}T{hm}[America/Toronto]")
            .parse::<jiff::ZonedDateTime>()
            .unwrap()
            .timestamp()
    }

    #[test]
    fn default_window_edges() {
        let (s, e) = (time(19, 0, 0, 0), time(7, 0, 0, 0));
        for (hm, night) in [
            ("18:59", false),
            ("19:00", true),
            ("23:59", true),
            ("00:00", true),
            ("06:59", true),
            ("07:00", false),
            ("12:00", false),
        ] {
            assert_eq!(is_night(at("2026-11-20", hm), &tz(), s, e), night, "{hm}");
        }
    }

    #[test]
    fn window_that_does_not_cross_midnight() {
        let (s, e) = (time(13, 0, 0, 0), time(15, 0, 0, 0));
        assert!(!in_window(time(12, 59, 0, 0), s, e));
        assert!(in_window(time(13, 0, 0, 0), s, e));
        assert!(in_window(time(14, 59, 0, 0), s, e));
        assert!(!in_window(time(15, 0, 0, 0), s, e));
        assert!(!in_window(time(23, 0, 0, 0), s, e));
    }

    #[test]
    fn equal_ends_is_an_empty_window() {
        let t = time(19, 0, 0, 0);
        assert!(!in_window(t, t, t));
        assert!(!in_window(time(3, 0, 0, 0), t, t));
    }

    #[test]
    fn the_tag_follows_the_wall_clock_across_dst() {
        let (s, e) = (time(19, 0, 0, 0), time(7, 0, 0, 0));
        // Spring forward, 2026-03-08 02:00 -> 03:00. 01:30 and 03:30 are an hour
        // apart in real time, and both are inside the night window.
        let before = at("2026-03-08", "01:30");
        let after = at("2026-03-08", "03:30");
        assert_eq!((after - before).as_mins(), 60);
        assert!(is_night(before, &tz(), s, e) && is_night(after, &tz(), s, e));
        // 06:30 the same morning is still night, 07:00 isn't.
        assert!(is_night(at("2026-03-08", "06:30"), &tz(), s, e));
        assert!(!is_night(at("2026-03-08", "07:00"), &tz(), s, e));

        // Fall back, 2026-11-01 02:00 -> 01:00: 01:30 happens twice; both are night.
        let first = "2026-11-01T01:30-04:00".parse::<Timestamp>().unwrap();
        let second = "2026-11-01T01:30-05:00".parse::<Timestamp>().unwrap();
        assert_eq!((second - first).as_mins(), 60);
        assert!(is_night(first, &tz(), s, e) && is_night(second, &tz(), s, e));
        // A nap that starts at 18:30 on the short day is still a nap.
        assert!(!is_night(at("2026-11-01", "18:30"), &tz(), s, e));
    }
}
