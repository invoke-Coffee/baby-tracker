//! Checking a test result against its type's readings: one value per
//! reading, of the reading's kind, nothing missing and nothing extra.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "result_kind", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum ResultKind {
    Number,
    PassFail,
    Score,
}

/// What a reading allows.
#[derive(Clone, Debug)]
pub struct ReadingRule {
    pub id: Uuid,
    pub key: String,
    pub kind: ResultKind,
    /// The most a score can be (Apgar: 10).
    pub max: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ValueIn {
    pub reading_key: String,
    /// For `number` and `score` readings.
    pub numeric_value: Option<f64>,
    /// For `pass_fail` readings.
    pub passed: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValueOut {
    pub reading_id: Uuid,
    pub numeric_value: Option<f64>,
    pub passed: Option<bool>,
}

/// The values to store, or the problem (a message naming the reading).
pub fn check(rules: &[ReadingRule], values: &[ValueIn]) -> Result<Vec<ValueOut>, String> {
    let mut out = vec![];
    for v in values {
        if !rules.iter().any(|r| r.key == v.reading_key) {
            return Err(format!("{}: not a reading of this test", v.reading_key));
        }
    }
    for r in rules {
        let mine: Vec<&ValueIn> = values.iter().filter(|v| v.reading_key == r.key).collect();
        let v = match mine.as_slice() {
            [] => return Err(format!("{}: missing", r.key)),
            [v] => v,
            _ => return Err(format!("{}: given more than once", r.key)),
        };
        match r.kind {
            ResultKind::PassFail => {
                if v.numeric_value.is_some() || v.passed.is_none() {
                    return Err(format!(
                        "{}: give passed (true or false), not a number",
                        r.key
                    ));
                }
                out.push(ValueOut {
                    reading_id: r.id,
                    numeric_value: None,
                    passed: v.passed,
                });
            }
            ResultKind::Number | ResultKind::Score => {
                let n = match (v.numeric_value, v.passed) {
                    (Some(n), None) if n.is_finite() => n,
                    _ => return Err(format!("{}: give a number", r.key)),
                };
                // Numbers can be negative (base excess); scores can't.
                if n.abs() > 1e9 || (r.kind == ResultKind::Score && n < 0.0) {
                    return Err(format!("{}: out of range", r.key));
                }
                if r.kind == ResultKind::Score && (n.fract() != 0.0 || r.max.is_some_and(|m| n > m))
                {
                    return Err(format!(
                        "{}: a whole score{}",
                        r.key,
                        r.max.map(|m| format!(" from 0 to {m}")).unwrap_or_default()
                    ));
                }
                out.push(ValueOut {
                    reading_id: r.id,
                    numeric_value: Some(n),
                    passed: None,
                });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(key: &str, kind: ResultKind, max: Option<f64>) -> ReadingRule {
        ReadingRule {
            id: Uuid::new_v4(),
            key: key.into(),
            kind,
            max,
        }
    }
    fn num(k: &str, n: f64) -> ValueIn {
        ValueIn {
            reading_key: k.into(),
            numeric_value: Some(n),
            passed: None,
        }
    }
    fn pf(k: &str, p: bool) -> ValueIn {
        ValueIn {
            reading_key: k.into(),
            numeric_value: None,
            passed: Some(p),
        }
    }

    #[test]
    fn pulse_oximetry_needs_all_three_readings_of_the_right_kind() {
        let rules = [
            rule("hand", ResultKind::Number, None),
            rule("foot", ResultKind::Number, None),
            rule("passed", ResultKind::PassFail, None),
        ];
        let ok = check(
            &rules,
            &[num("hand", 98.0), num("foot", 97.0), pf("passed", true)],
        )
        .unwrap();
        assert_eq!(ok.len(), 3);
        assert_eq!(
            ok[2],
            ValueOut {
                reading_id: rules[2].id,
                numeric_value: None,
                passed: Some(true)
            }
        );
        assert_eq!(
            check(&rules, &[num("hand", 98.0), pf("passed", true)]).unwrap_err(),
            "foot: missing"
        );
        assert!(
            check(
                &rules,
                &[num("hand", 98.0), num("foot", 97.0), num("passed", 1.0)]
            )
            .unwrap_err()
            .starts_with("passed: give passed")
        );
        assert!(
            check(
                &rules,
                &[
                    num("hand", 98.0),
                    num("foot", 97.0),
                    pf("passed", true),
                    num("toe", 1.0)
                ]
            )
            .unwrap_err()
            .starts_with("toe: not a reading")
        );
        assert!(
            check(
                &rules,
                &[
                    num("hand", 98.0),
                    num("hand", 99.0),
                    num("foot", 97.0),
                    pf("passed", true)
                ]
            )
            .unwrap_err()
            .contains("more than once")
        );
    }

    #[test]
    fn hearing_is_one_pass_or_fail_per_ear() {
        let rules = [
            rule("left_ear", ResultKind::PassFail, None),
            rule("right_ear", ResultKind::PassFail, None),
        ];
        assert!(check(&rules, &[pf("left_ear", true), pf("right_ear", false)]).is_ok());
        let both = ValueIn {
            reading_key: "left_ear".into(),
            numeric_value: Some(1.0),
            passed: Some(true),
        };
        assert!(check(&rules, &[both, pf("right_ear", true)]).is_err());
        assert_eq!(
            check(&rules, &[pf("left_ear", true)]).unwrap_err(),
            "right_ear: missing"
        );
    }

    #[test]
    fn scores_are_whole_and_within_the_maximum() {
        let rules = [rule("one_minute", ResultKind::Score, Some(10.0))];
        assert!(check(&rules, &[num("one_minute", 9.0)]).is_ok());
        assert!(check(&rules, &[num("one_minute", 11.0)]).is_err());
        assert!(check(&rules, &[num("one_minute", 8.5)]).is_err());
        assert!(check(&rules, &[num("one_minute", -1.0)]).is_err());
        assert!(
            check(
                &[rule("v", ResultKind::Number, None)],
                &[num("v", f64::NAN)]
            )
            .is_err()
        );
    }
}
