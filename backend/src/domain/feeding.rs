//! Breast-feed segments and the side suggestion.
//!
//! A breast feed is a list of side segments. At most one is open (no
//! `ended_at`) while the feed runs; none is open while it's paused.

use serde::{Deserialize, Serialize};

use crate::db::Ts;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Segment {
    pub side: Side,
    pub started_at: Ts,
    pub ended_at: Option<Ts>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SideRule {
    /// Start on the side the last feed didn't start on.
    AlternateStart,
    /// Start on the side the last feed ended on.
    LastEnded,
}

impl SideRule {
    pub fn as_str(self) -> &'static str {
        match self {
            SideRule::AlternateStart => "alternate_start",
            SideRule::LastEnded => "last_ended",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// `at` is before the segment it would close or the feed's start.
    TooEarly,
    /// Switching while paused with no segment to switch from.
    NoSide,
}

pub fn open(segs: &[Segment]) -> Option<&Segment> {
    segs.iter().find(|s| s.ended_at.is_none())
}

/// The side being fed now, or `None` while paused.
pub fn current_side(segs: &[Segment]) -> Option<Side> {
    open(segs).map(|s| s.side)
}

fn close_open(segs: &mut [Segment], at: Ts) -> Result<(), Refused> {
    if let Some(s) = segs.iter_mut().find(|s| s.ended_at.is_none()) {
        if at < s.started_at {
            return Err(Refused::TooEarly);
        }
        s.ended_at = Some(at);
    }
    Ok(())
}

/// Close the open segment and open the other side. While paused, it resumes
/// on the side opposite the last one fed.
pub fn switch(segs: &mut Vec<Segment>, at: Ts) -> Result<(), Refused> {
    let from = current_side(segs).or_else(|| segs.last().map(|s| s.side));
    let Some(from) = from else {
        return Err(Refused::NoSide);
    };
    close_open(segs, at)?;
    segs.push(Segment {
        side: from.other(),
        started_at: at,
        ended_at: None,
    });
    Ok(())
}

/// Close the open segment without opening another. Pausing twice is a no-op.
pub fn pause(segs: &mut [Segment], at: Ts) -> Result<(), Refused> {
    close_open(segs, at)
}

/// Open a segment on `side`. Already feeding on that side: no-op. On the
/// other side: same as a switch.
pub fn resume(segs: &mut Vec<Segment>, side: Side, at: Ts) -> Result<(), Refused> {
    match current_side(segs) {
        Some(s) if s == side => Ok(()),
        _ => {
            if let Some(last) = segs.last()
                && at < last.ended_at.unwrap_or(last.started_at)
            {
                return Err(Refused::TooEarly);
            }
            close_open(segs, at)?;
            segs.push(Segment {
                side,
                started_at: at,
                ended_at: None,
            });
            Ok(())
        }
    }
}

/// Stop at `at`, which may be earlier than now ("finished 10 minutes ago"):
/// segments that started at or after it are dropped, and the rest end by it.
pub fn stop(segs: &mut Vec<Segment>, feed_started: Ts, at: Ts) -> Result<(), Refused> {
    if at < feed_started {
        return Err(Refused::TooEarly);
    }
    segs.retain(|s| s.started_at < at || s.started_at == feed_started);
    for s in segs.iter_mut() {
        let end = s.ended_at.map_or(at, |e| e.min(at));
        s.ended_at = Some(end.max(s.started_at));
    }
    Ok(())
}

/// Check segments given by hand (a past feed, or an edit): each inside the
/// feed, in order, not overlapping, and all closed once the feed has ended.
pub fn valid(segs: &[Segment], started: Ts, ended: Option<Ts>) -> Result<(), &'static str> {
    let mut prev_end = started;
    for (i, s) in segs.iter().enumerate() {
        if s.started_at < prev_end {
            return Err("segments must be in order, inside the feed, and not overlap");
        }
        match (s.ended_at, ended) {
            (Some(e), _) if e < s.started_at => return Err("a segment ends before it starts"),
            (Some(e), Some(fe)) if e > fe => return Err("a segment ends after the feed"),
            (None, Some(_)) => return Err("a finished feed can't have an open segment"),
            (None, None) if i + 1 != segs.len() => {
                return Err("only the last segment can be open");
            }
            _ => {}
        }
        prev_end = s.ended_at.unwrap_or(s.started_at);
    }
    Ok(())
}

/// The sides after the feed's start or end moved: the first side starts with
/// the feed (if it did, or if it would now start before it), the last ends
/// with it (likewise), and sides wholly outside the new times are dropped.
pub fn refit(segs: &[Segment], old: (Ts, Option<Ts>), new: (Ts, Option<Ts>)) -> Vec<Segment> {
    let (start, end) = new;
    let mut out: Vec<Segment> = segs
        .iter()
        .filter(|s| s.ended_at.is_none_or(|e| e > start) && end.is_none_or(|e| s.started_at < e))
        .cloned()
        .collect();
    if let Some(first) = out.first_mut()
        && (first.started_at == old.0 || first.started_at < start)
    {
        first.started_at = start;
    }
    if let (Some(last), Some(end)) = (out.last_mut(), end)
        && (last.ended_at == old.1 || last.ended_at.is_some_and(|e| e > end))
    {
        last.ended_at = Some(end);
    }
    out
}

/// Seconds fed on each side, counting an open segment up to `now`.
pub fn side_seconds(segs: &[Segment], now: Ts) -> (i64, i64) {
    segs.iter().fold((0, 0), |(l, r), s| {
        let secs = (s.ended_at.unwrap_or(now).0 - s.started_at.0).as_secs();
        match s.side {
            Side::Left => (l + secs, r),
            Side::Right => (l, r + secs),
        }
    })
}

/// The side to start the next feed on, from the last breast feed's segments.
pub fn suggest(rule: SideRule, last_feed: &[Segment]) -> Option<Side> {
    match rule {
        SideRule::AlternateStart => last_feed.first().map(|s| s.side.other()),
        SideRule::LastEnded => last_feed.last().map(|s| s.side),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Side::*;

    fn t(min: i64) -> Ts {
        Ts(jiff::Timestamp::from_second(1_800_000_000 + min * 60).unwrap())
    }
    fn seg(side: Side, a: i64, b: Option<i64>) -> Segment {
        Segment {
            side,
            started_at: t(a),
            ended_at: b.map(t),
        }
    }

    #[test]
    fn switch_pause_resume_stop() {
        let mut s = vec![seg(Left, 0, None)];
        switch(&mut s, t(10)).unwrap();
        assert_eq!(s, vec![seg(Left, 0, Some(10)), seg(Right, 10, None)]);
        pause(&mut s, t(15)).unwrap();
        pause(&mut s, t(16)).unwrap(); // twice: no-op
        assert_eq!(current_side(&s), None);
        assert_eq!(s[1], seg(Right, 10, Some(15)));
        resume(&mut s, Right, t(18)).unwrap();
        resume(&mut s, Right, t(19)).unwrap(); // same side: no-op
        assert_eq!(s.len(), 3);
        stop(&mut s, t(0), t(25)).unwrap();
        assert_eq!(s[2], seg(Right, 18, Some(25)));
        assert_eq!(side_seconds(&s, t(99)), (600, 12 * 60));
    }

    #[test]
    fn switch_while_paused_takes_the_other_side() {
        let mut s = vec![seg(Left, 0, Some(5))];
        switch(&mut s, t(8)).unwrap();
        assert_eq!(s[1], seg(Right, 8, None));
        assert_eq!(switch(&mut Vec::new(), t(1)), Err(Refused::NoSide));
    }

    #[test]
    fn times_cannot_go_backwards() {
        let mut s = vec![seg(Left, 10, None)];
        assert_eq!(switch(&mut s, t(5)), Err(Refused::TooEarly));
        assert_eq!(pause(&mut s, t(5)), Err(Refused::TooEarly));
        let mut p = vec![seg(Left, 0, Some(10))];
        assert_eq!(resume(&mut p, Right, t(9)), Err(Refused::TooEarly));
        assert_eq!(stop(&mut s, t(10), t(9)), Err(Refused::TooEarly));
    }

    #[test]
    fn stopping_in_the_past_drops_later_segments() {
        // Left 0-10, right from 10; "finished at 8" (forgot to stop).
        let mut s = vec![seg(Left, 0, Some(10)), seg(Right, 10, None)];
        stop(&mut s, t(0), t(8)).unwrap();
        assert_eq!(s, vec![seg(Left, 0, Some(8))]);
        // The first segment always stays, even if it starts exactly at `at`.
        let mut one = vec![seg(Right, 3, None)];
        stop(&mut one, t(3), t(3)).unwrap();
        assert_eq!(one, vec![seg(Right, 3, Some(3))]);
    }

    #[test]
    fn hand_entered_segments_are_checked() {
        let ok = [seg(Left, 0, Some(10)), seg(Right, 12, Some(20))];
        assert!(valid(&ok, t(0), Some(t(20))).is_ok());
        assert!(valid(&[], t(0), Some(t(20))).is_ok());
        assert!(
            valid(
                &[seg(Left, 0, Some(10)), seg(Right, 5, Some(20))],
                t(0),
                Some(t(20))
            )
            .is_err()
        );
        assert!(valid(&[seg(Left, 0, Some(30))], t(0), Some(t(20))).is_err());
        assert!(valid(&[seg(Left, -1, Some(5))], t(0), Some(t(20))).is_err());
        assert!(valid(&[seg(Left, 0, None)], t(0), Some(t(20))).is_err());
        assert!(valid(&[seg(Left, 0, None), seg(Right, 5, None)], t(0), None).is_err());
        assert!(valid(&[seg(Left, 0, Some(5)), seg(Right, 5, None)], t(0), None).is_ok());
    }

    #[test]
    fn side_suggestion() {
        let both = [seg(Left, 0, Some(10)), seg(Right, 10, Some(20))];
        assert_eq!(suggest(SideRule::AlternateStart, &both), Some(Right));
        assert_eq!(suggest(SideRule::LastEnded, &both), Some(Right));
        let left_only = [seg(Left, 0, Some(10))];
        assert_eq!(suggest(SideRule::AlternateStart, &left_only), Some(Right));
        assert_eq!(suggest(SideRule::LastEnded, &left_only), Some(Left));
        // With a pause in the middle: started left, ended right after a break.
        let paused = [
            seg(Left, 0, Some(5)),
            seg(Left, 8, Some(12)),
            seg(Right, 12, Some(20)),
        ];
        assert_eq!(suggest(SideRule::AlternateStart, &paused), Some(Right));
        assert_eq!(suggest(SideRule::LastEnded, &paused), Some(Right));
        let started_right = [seg(Right, 0, Some(5)), seg(Left, 5, Some(9))];
        assert_eq!(
            suggest(SideRule::AlternateStart, &started_right),
            Some(Left)
        );
        assert_eq!(suggest(SideRule::LastEnded, &started_right), Some(Left));
        assert_eq!(suggest(SideRule::AlternateStart, &[]), None);
    }
}
