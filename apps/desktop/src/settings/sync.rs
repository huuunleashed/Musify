//! The settings kept in step with the account (`apps/web/src/sync/merge.ts`, `docs.ts`): flat
//! keys, one per setting, so each merges on its own. This is the document's shape and its
//! three-way merge; reading and applying it is `Settings::to_doc` and `Settings::apply_doc`.

use std::collections::BTreeMap;

use serde_json::Value;

/// `theme.mode`, `glass.clarity`, `wallpaper.id`…: strings, numbers, booleans and nulls.
pub type Doc = BTreeMap<String, Value>;

/// A settings document as the server stored it: whatever is not a plain value is dropped, and
/// whole numbers are held as floats, so `1` and `1.0` are one value as they are in JavaScript.
pub fn parse(raw: &Value) -> Doc {
    let Some(object) = raw.as_object() else {
        return Doc::new();
    };
    object
        .iter()
        .filter_map(|(key, value)| {
            let value = match value {
                Value::Null | Value::Bool(_) | Value::String(_) => value.clone(),
                Value::Number(n) => Value::from(n.as_f64().filter(|f| f.is_finite())?),
                Value::Array(_) | Value::Object(_) => return None,
            };
            Some((key.clone(), value))
        })
        .collect()
}

/// The side that changed a value since `base`; this device's when both did (`pickChanged`).
fn pick_changed<'a>(base: Option<&Value>, local: &'a Value, remote: &'a Value) -> &'a Value {
    match base {
        None => local,
        Some(b) if local == b => remote,
        Some(_) => local,
    }
}

/// Per setting: whichever side changed it since the base; this device's if both did
/// (`mergeSettings`).
pub fn merge(base: Option<&Doc>, local: &Doc, remote: &Doc) -> Doc {
    let mut merged = remote.clone();
    for (key, value) in local {
        let chosen = match remote.get(key) {
            None => value,
            Some(theirs) => pick_changed(base.and_then(|b| b.get(key)), value, theirs),
        };
        merged.insert(key.clone(), chosen.clone());
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn doc(v: Value) -> Doc {
        parse(&v)
    }

    #[test]
    fn only_plain_values_are_kept() {
        let d = doc(json!({ "a": "x", "b": 1, "c": true, "d": null, "e": [1], "f": { "g": 1 } }));
        assert_eq!(d.keys().cloned().collect::<Vec<_>>(), ["a", "b", "c", "d"]);
        // A whole number is the same value however the server wrote it.
        assert_eq!(doc(json!({ "n": 1 })), doc(json!({ "n": 1.0 })));
        assert!(parse(&json!("nope")).is_empty());
        assert!(parse(&json!([1, 2])).is_empty());
    }

    #[test]
    fn a_setting_changed_on_one_side_takes_that_side() {
        let base = doc(json!({ "theme.mode": "dark", "glass.clarity": 0.95 }));
        // Here: the mode. There: the clarity.
        let local = doc(json!({ "theme.mode": "light", "glass.clarity": 0.95 }));
        let remote = doc(json!({ "theme.mode": "dark", "glass.clarity": 0.4 }));
        let merged = merge(Some(&base), &local, &remote);
        assert_eq!(merged["theme.mode"], json!("light"));
        assert_eq!(merged["glass.clarity"], json!(0.4));
    }

    #[test]
    fn a_setting_changed_on_both_sides_keeps_this_devices() {
        let base = doc(json!({ "theme.accent": "artwork" }));
        let local = doc(json!({ "theme.accent": "teal" }));
        let remote = doc(json!({ "theme.accent": "rose" }));
        assert_eq!(
            merge(Some(&base), &local, &remote)["theme.accent"],
            json!("teal")
        );
    }

    #[test]
    fn without_a_base_this_device_wins_and_the_rest_comes_along() {
        let local = doc(json!({ "theme.mode": "oled" }));
        let remote = doc(json!({ "theme.mode": "paper", "motion.speed": 1.5 }));
        let merged = merge(None, &local, &remote);
        assert_eq!(merged["theme.mode"], json!("oled"));
        // Whatever only the account has stays.
        assert_eq!(merged["motion.speed"], json!(1.5));
        // And what only this device has goes up.
        let more = doc(json!({ "theme.mode": "oled", "wallpaper.id": "none" }));
        assert!(merge(None, &more, &remote).contains_key("wallpaper.id"));
    }
}
