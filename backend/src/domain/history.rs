//! Record history: which fields an edit changed.

use serde_json::Value;

/// Top-level fields whose values differ between `before` and `after`, ignoring
/// bookkeeping fields. An empty result means the edit changed nothing.
pub fn changed_fields(before: &Value, after: &Value) -> Vec<String> {
    const IGNORED: &[&str] = &["updated_at", "created_at", "created_by"];
    let (Some(b), Some(a)) = (before.as_object(), after.as_object()) else {
        return if before == after {
            vec![]
        } else {
            vec!["*".into()]
        };
    };
    let mut keys: Vec<&String> = b.keys().chain(a.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| !IGNORED.contains(&k.as_str()))
        .filter(|k| b.get(*k).unwrap_or(&Value::Null) != a.get(*k).unwrap_or(&Value::Null))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reports_changed_added_and_removed_fields() {
        let before = json!({"kind": "wet", "note": null, "color": "yellow", "updated_at": "a"});
        let after = json!({"kind": "both", "note": "big one", "updated_at": "b", "extra": 1});
        assert_eq!(
            changed_fields(&before, &after),
            ["color", "extra", "kind", "note"]
        );
    }

    #[test]
    fn bookkeeping_only_is_no_change() {
        let before = json!({"kind": "wet", "updated_at": "a", "created_at": "x"});
        let after = json!({"kind": "wet", "updated_at": "b", "created_at": "y"});
        assert!(changed_fields(&before, &after).is_empty());
    }

    #[test]
    fn null_and_missing_are_the_same() {
        assert!(changed_fields(&json!({"note": null}), &json!({})).is_empty());
    }
}
