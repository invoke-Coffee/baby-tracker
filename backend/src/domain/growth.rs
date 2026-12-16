//! WHO growth percentiles. The WHO tables give L, M and S for each day of age;
//! a measurement becomes a z-score with the LMS formula, and a percentile from
//! the normal distribution. The tables are embedded from `data/who/*.txt`, which
//! `data/who/fetch.sh` (`just who`) downloads from the WHO.
//!
//! Weight follows the WHO's "restricted application" beyond ±3 SD (its
//! distribution is skewed, so the LMS tail is replaced with a straight line
//! through the 2 and 3 SD values). Length and head have L = 1 (normal) and
//! need no adjustment.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::db::children::Sex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Indicator {
    Weight,
    Length,
    Head,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lms {
    pub l: f64,
    pub m: f64,
    pub s: f64,
}

/// The last day the WHO tables cover (five years).
pub const MAX_DAY: i64 = 1826;
/// Born before 37 weeks: percentiles use corrected age.
pub const PRETERM_DAYS: i32 = 259;
/// Term: 40 weeks.
pub const TERM_DAYS: i32 = 280;
/// Corrected age is used until this chronological age (24 months).
pub const CORRECT_UNTIL_DAYS: i64 = 731;

struct Table {
    male: Vec<Lms>,
    female: Vec<Lms>,
}

/// The WHO's tab-separated `sex age l m s`, sex 1 male and 2 female.
fn parse(tsv: &str) -> Table {
    let mut t = Table {
        male: vec![],
        female: vec![],
    };
    for line in tsv.lines().skip(1).map(str::trim).filter(|l| !l.is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        let lms = Lms {
            l: f[2].parse().unwrap(),
            m: f[3].parse().unwrap(),
            s: f[4].parse().unwrap(),
        };
        let v = if f[0] == "1" {
            &mut t.male
        } else {
            &mut t.female
        };
        assert_eq!(
            v.len(),
            f[1].parse::<usize>().unwrap(),
            "WHO table rows are one per day, in order"
        );
        v.push(lms);
    }
    assert_eq!(
        (t.male.len(), t.female.len()),
        (MAX_DAY as usize + 1, MAX_DAY as usize + 1)
    );
    t
}

fn table(i: Indicator) -> &'static Table {
    static W: OnceLock<Table> = OnceLock::new();
    static L: OnceLock<Table> = OnceLock::new();
    static H: OnceLock<Table> = OnceLock::new();
    match i {
        Indicator::Weight => {
            W.get_or_init(|| parse(include_str!("../../../data/who/weianthro.txt")))
        }
        Indicator::Length => {
            L.get_or_init(|| parse(include_str!("../../../data/who/lenanthro.txt")))
        }
        Indicator::Head => H.get_or_init(|| parse(include_str!("../../../data/who/hcanthro.txt"))),
    }
}

/// L, M and S for a day of age, or `None` outside 0 to five years.
pub fn lms(i: Indicator, sex: Sex, age_days: i64) -> Option<Lms> {
    if !(0..=MAX_DAY).contains(&age_days) {
        return None;
    }
    let t = table(i);
    let v = match sex {
        Sex::Male => &t.male,
        Sex::Female => &t.female,
    };
    v.get(age_days as usize).copied()
}

/// The measurement at a z-score (the curve for that z).
pub fn value_at(p: Lms, z: f64) -> f64 {
    if p.l == 0.0 {
        p.m * (p.s * z).exp()
    } else {
        p.m * (1.0 + p.l * p.s * z).powf(1.0 / p.l)
    }
}

/// The z-score of a measurement (`y` in kg or cm).
pub fn z_score(i: Indicator, p: Lms, y: f64) -> f64 {
    let z = if p.l == 0.0 {
        (y / p.m).ln() / p.s
    } else {
        ((y / p.m).powf(p.l) - 1.0) / (p.l * p.s)
    };
    if i != Indicator::Weight || z.abs() <= 3.0 {
        return z;
    }
    let (sd2, sd3) = (value_at(p, 2.0 * z.signum()), value_at(p, 3.0 * z.signum()));
    if z > 0.0 {
        3.0 + (y - sd3) / (sd3 - sd2)
    } else {
        -3.0 + (y - sd3) / (sd2 - sd3)
    }
}

/// Standard normal CDF.
pub fn phi(z: f64) -> f64 {
    0.5 * erfc(-z / std::f64::consts::SQRT_2)
}

/// Complementary error function, relative error under 1.2e-7 (Numerical Recipes' erfcc).
fn erfc(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let r = t
        * (-z * z - 1.265_512_23
            + t * (1.000_023_68
                + t * (0.374_091_96
                    + t * (0.096_784_18
                        + t * (-0.186_288_06
                            + t * (0.278_868_07
                                + t * (-1.135_203_98
                                    + t * (1.488_515_87
                                        + t * (-0.822_152_23 + t * 0.170_872_77)))))))))
            .exp();
    if x >= 0.0 { r } else { 2.0 - r }
}

/// The percentile (0 to 100) of a measurement.
pub fn percentile(i: Indicator, p: Lms, y: f64) -> f64 {
    phi(z_score(i, p, y)) * 100.0
}

/// The age the percentiles use: corrected for a baby born before 37 weeks,
/// until 24 months of chronological age. Negative before term-equivalent age.
pub fn reading_age(age_days: i64, gestational_age_days: Option<i32>) -> (i64, bool) {
    match gestational_age_days {
        Some(ga) if ga < PRETERM_DAYS && age_days < CORRECT_UNTIL_DAYS => {
            (age_days - i64::from(TERM_DAYS - ga), true)
        }
        _ => (age_days, false),
    }
}

/// The bands drawn on the chart.
pub const BAND_Z: [(u8, f64); 5] = [
    (3, -1.880_793_6),
    (15, -1.036_433_4),
    (50, 0.0),
    (85, 1.036_433_4),
    (97, 1.880_793_6),
];

/// Feeding guide: 2.5 fl oz of milk or formula per pound of body weight a
/// day, and at most 32 fl oz.
pub const TARGET_ML_PER_KG: f64 = 2.5 * 29.573_529_562_5 / 0.453_592_37;
pub const TARGET_MAX_ML: f64 = 32.0 * 29.573_529_562_5;

/// The day's milk target for a weight in kg, in ml.
pub fn daily_target_ml(kg: f64) -> f64 {
    (kg * TARGET_ML_PER_KG).min(TARGET_MAX_ML)
}

/// A weigh-in: age in days and kg.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weighed {
    pub age_days: i64,
    pub kg: f64,
}

/// The weight on a day of age. Between weigh-ins it's interpolated; before
/// the first and after the last it follows that weigh-in's WHO percentile
/// (by corrected age when it applies), or stays flat where the tables don't
/// reach. `weights` is oldest first; a day with several keeps the last.
pub fn weight_on(weights: &[Weighed], age: i64, sex: Sex, ga: Option<i32>) -> Option<f64> {
    let mut days: Vec<Weighed> = Vec::with_capacity(weights.len());
    for w in weights {
        match days.last_mut() {
            Some(d) if d.age_days == w.age_days => *d = *w,
            _ => days.push(*w),
        }
    }
    let along = |w: Weighed| {
        let at = |a: i64| lms(Indicator::Weight, sex, reading_age(a, ga).0);
        match (at(w.age_days), at(age)) {
            (Some(from), Some(to)) => value_at(to, z_score(Indicator::Weight, from, w.kg)),
            _ => w.kg,
        }
    };
    let (first, last) = (*days.first()?, *days.last()?);
    if age <= first.age_days {
        return Some(if age == first.age_days {
            first.kg
        } else {
            along(first)
        });
    }
    if age >= last.age_days {
        return Some(if age == last.age_days {
            last.kg
        } else {
            along(last)
        });
    }
    let after = days.iter().position(|w| w.age_days >= age)?;
    let (a, b) = (days[after - 1], days[after]);
    let t = (age - a.age_days) as f64 / (b.age_days - a.age_days) as f64;
    Some(a.kg + (b.kg - a.kg) * t)
}

#[cfg(test)]
mod tests {
    #[test]
    fn growth_and_milestones_stop_correcting_on_the_same_day() {
        let born: jiff::civil::Date = "2026-01-01".parse().unwrap();
        for days in [729_i64, 730, 731, 732] {
            let today = born + jiff::Span::new().days(days);
            let m = crate::domain::milestones::age(born, today, Some(220));
            let (_, g) = reading_age(days, Some(220));
            assert_eq!(m.corrected_days.is_some(), g, "day {days}");
        }
    }

    use super::*;

    #[test]
    fn the_daily_target_is_2_5_oz_per_lb_up_to_32_oz() {
        // 10 lb: 25 fl oz.
        let kg = 10.0 * 0.453_592_37;
        assert!((daily_target_ml(kg) - 25.0 * 29.573_529_562_5).abs() < 0.01);
        assert!((TARGET_ML_PER_KG - 163.0).abs() < 0.1);
        assert!((daily_target_ml(20.0) - TARGET_MAX_ML).abs() < 1e-9);
    }

    #[test]
    fn weights_are_interpolated_and_projected_along_the_percentile() {
        let w = |age_days, kg| Weighed { age_days, kg };
        let ws = [w(0, 3.3), w(10, 3.0), w(10, 3.4), w(30, 4.4)];
        assert_eq!(weight_on(&[], 5, Sex::Female, None), None);
        // A day with two weigh-ins keeps the last; between, a straight line.
        assert_eq!(weight_on(&ws, 10, Sex::Female, None), Some(3.4));
        assert!((weight_on(&ws, 20, Sex::Female, None).unwrap() - 3.9).abs() < 1e-9);
        assert!((weight_on(&ws, 5, Sex::Female, None).unwrap() - 3.35).abs() < 1e-9);
        // After the last: the same z-score at the later age.
        let z = |age: i64, kg: f64| {
            z_score(
                Indicator::Weight,
                lms(Indicator::Weight, Sex::Female, age).unwrap(),
                kg,
            )
        };
        let later = weight_on(&ws, 60, Sex::Female, None).unwrap();
        assert!(later > 4.4);
        assert!((z(60, later) - z(30, 4.4)).abs() < 1e-6);
        // Preterm before term-equivalent age: the tables don't reach, so it stays flat.
        assert_eq!(
            weight_on(&[w(0, 2.0)], 7, Sex::Female, Some(224)),
            Some(2.0)
        );
    }

    #[test]
    fn matches_the_published_percentile_tables() {
        // WHO's expanded tables: the value at each percentile, three decimals.
        let csv = include_str!("../../tests/data/who_percentiles.csv");
        let mut n = 0;
        for line in csv.lines().skip(1) {
            let f: Vec<&str> = line.split(',').collect();
            let ind = match f[0] {
                "weight" => Indicator::Weight,
                "length" => Indicator::Length,
                _ => Indicator::Head,
            };
            let sex = if f[1] == "male" {
                Sex::Male
            } else {
                Sex::Female
            };
            let (age, want, y): (i64, f64, f64) = (
                f[2].parse().unwrap(),
                f[3].parse().unwrap(),
                f[4].parse().unwrap(),
            );
            let p = lms(ind, sex, age).unwrap();
            let got = percentile(ind, p, y);
            // Rounding the value to 0.001 moves the percentile a little, most at the steep middle.
            assert!((got - want).abs() < 0.05, "{line}: got {got}");
            // And the curve at that percentile's z gives the published value.
            let z = BAND_Z
                .iter()
                .find(|(pc, _)| f64::from(*pc) == want)
                .map(|b| b.1);
            if let Some(z) = z {
                assert!(
                    (value_at(p, z) - y).abs() < 0.0006,
                    "{line}: curve {}",
                    value_at(p, z)
                );
            }
            n += 1;
        }
        assert_eq!(n, 504);
    }

    #[test]
    fn known_points() {
        // A boy's median birth weight is the 50th percentile; L = 0.3487.
        let p = lms(Indicator::Weight, Sex::Male, 0).unwrap();
        assert_eq!(
            p,
            Lms {
                l: 0.3487,
                m: 3.3464,
                s: 0.14602
            }
        );
        assert!((percentile(Indicator::Weight, p, 3.3464) - 50.0).abs() < 1e-4);
        assert!((phi(1.959_964) - 0.975).abs() < 2e-7);
        assert!((phi(-2.326_348) - 0.01).abs() < 2e-7);
        assert!(lms(Indicator::Head, Sex::Female, MAX_DAY + 1).is_none());
        assert!(lms(Indicator::Head, Sex::Female, -1).is_none());
    }

    #[test]
    fn weight_beyond_three_sd_uses_the_restricted_tail() {
        let p = lms(Indicator::Weight, Sex::Female, 365).unwrap();
        let (sd2, sd3) = (value_at(p, 2.0), value_at(p, 3.0));
        // Half a step past +3 SD is z = 3.5 on the straight-line tail.
        let z = z_score(Indicator::Weight, p, sd3 + (sd3 - sd2) / 2.0);
        assert!((z - 3.5).abs() < 1e-9, "{z}");
        let (n2, n3) = (value_at(p, -2.0), value_at(p, -3.0));
        let z = z_score(Indicator::Weight, p, n3 - (n2 - n3));
        assert!((z + 4.0).abs() < 1e-9, "{z}");
        // Inside ±3 SD it's the plain LMS z.
        assert!((z_score(Indicator::Weight, p, value_at(p, 2.5)) - 2.5).abs() < 1e-9);
    }

    #[test]
    fn corrected_age_applies_under_37_weeks_until_24_months() {
        // Born at 32 weeks (224 days): eight weeks early.
        assert_eq!(reading_age(100, Some(224)), (44, true));
        assert_eq!(
            reading_age(30, Some(224)),
            (-26, true),
            "before term-equivalent age"
        );
        assert_eq!(reading_age(730, Some(224)), (674, true));
        assert_eq!(
            reading_age(731, Some(224)),
            (731, false),
            "chronological from 24 months"
        );
        // 259 days is 37 weeks: term, no correction; 258 is preterm.
        assert_eq!(reading_age(100, Some(259)), (100, false));
        assert_eq!(reading_age(100, Some(258)), (78, true));
        assert_eq!(reading_age(100, None), (100, false));
    }
}
