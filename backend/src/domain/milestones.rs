//! Age for milestones: days since birth in the household's calendar, and the
//! corrected age for a baby born before 37 weeks (used until two years).

use jiff::civil::Date;

/// Born before this many days of gestation (37 weeks): use the corrected age.
pub const PRETERM_DAYS: i32 = 259;
/// A full-term pregnancy (40 weeks), which the correction counts from.
pub const TERM_DAYS: i32 = 280;
/// Corrected age is used until this age (two years).
pub use super::growth::CORRECT_UNTIL_DAYS;
/// Days in an average month, for whole months of age.
const MONTH_DAYS: f64 = 30.4375;

#[derive(Debug, PartialEq, Eq)]
pub struct Age {
    pub days: i64,
    /// Only when it applies: born before 37 weeks and under two years old.
    pub corrected_days: Option<i64>,
}

impl Age {
    /// The age milestones are compared with: corrected when it applies.
    pub fn effective_days(&self) -> i64 {
        self.corrected_days.unwrap_or(self.days)
    }
    pub fn months(&self) -> i32 {
        (self.effective_days() as f64 / MONTH_DAYS).floor() as i32
    }
}

pub fn age(born: Date, today: Date, gestational_age_days: Option<i32>) -> Age {
    let days = i64::from((today - born).get_days()).max(0);
    let corrected_days = gestational_age_days
        .filter(|&ga| ga < PRETERM_DAYS && days < CORRECT_UNTIL_DAYS)
        .map(|ga| (days - i64::from(TERM_DAYS - ga)).max(0));
    Age {
        days,
        corrected_days,
    }
}

/// The checklist due now (the latest at or below `months`) and the next one.
pub fn checkpoints(months: i32, ages: &[i32]) -> (Option<i32>, Option<i32>) {
    let now = ages.iter().copied().filter(|&a| a <= months).max();
    let next = ages.iter().copied().filter(|&a| a > months).min();
    (now, next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn full_term_has_no_correction() {
        let a = age(date(2026, 11, 1), date(2027, 3, 2), Some(275));
        assert_eq!(
            a,
            Age {
                days: 121,
                corrected_days: None
            }
        );
        assert_eq!(a.months(), 3);
    }

    #[test]
    fn preterm_is_corrected_until_two() {
        // Born at 32 weeks (224 days): eight weeks early.
        let a = age(date(2026, 11, 1), date(2027, 3, 1), Some(224));
        assert_eq!((a.days, a.corrected_days), (120, Some(64)));
        assert_eq!(a.months(), 2);
        // Never below zero in the first weeks.
        assert_eq!(
            age(date(2026, 11, 1), date(2026, 11, 20), Some(224)).corrected_days,
            Some(0)
        );
        // From two years on, the plain age.
        assert_eq!(
            age(date(2026, 11, 1), date(2028, 11, 1), Some(224)).corrected_days,
            None
        );
        // Unknown gestation: no correction.
        assert_eq!(
            age(date(2026, 11, 1), date(2027, 1, 1), None).corrected_days,
            None
        );
    }

    #[test]
    fn months_are_whole_average_months() {
        let at = |d| age(date(2026, 11, 1), d, None).months();
        assert_eq!(at(date(2026, 12, 1)), 0, "30 days");
        assert_eq!(at(date(2026, 12, 2)), 1, "31 days");
        assert_eq!(at(date(2027, 11, 1)), 11, "365 days is 11.99 months");
        assert_eq!(at(date(2027, 11, 2)), 12);
    }

    #[test]
    fn the_checklist_due_now_and_next() {
        let ages = [2, 4, 6, 9, 12];
        assert_eq!(checkpoints(0, &ages), (None, Some(2)));
        assert_eq!(checkpoints(5, &ages), (Some(4), Some(6)));
        assert_eq!(checkpoints(9, &ages), (Some(9), Some(12)));
        assert_eq!(checkpoints(40, &ages), (Some(12), None));
    }
}
