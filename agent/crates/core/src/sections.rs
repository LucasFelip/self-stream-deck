//! Which tabs the panel shows and in what order (`sections` in `config.json`). Written by the manager only; the phone reads it with the
//! layout.
use serde_json::Value;

/// Every tab, in the order of a fresh install.
pub const ALL: [&str; 5] = ["apps", "windows", "sound", "pc", "power"];

/// A list that can be kept: known tabs, none twice, Apps among them (the editor and Back live there).
pub fn check(value: &Value) -> Option<Vec<&'static str>> {
    let list = value.as_array()?;
    let mut chosen = Vec::with_capacity(ALL.len());
    for item in list {
        let text = item.as_str()?;
        let known = ALL.into_iter().find(|id| *id == text)?;
        if chosen.contains(&known) {
            return None;
        }
        chosen.push(known);
    }
    chosen.contains(&"apps").then_some(chosen)
}

/// The tabs to show: the config's, or all of them when it says nothing valid.
pub fn effective(value: Option<&Value>) -> Vec<&'static str> {
    value.and_then(check).unwrap_or_else(|| ALL.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_list_of_known_tabs_with_apps_once_each() {
        assert_eq!(check(&json!(["apps"])), Some(vec!["apps"]));
        assert_eq!(
            check(&json!(["sound", "apps", "power"])),
            Some(vec!["sound", "apps", "power"])
        );
        for bad in [
            json!([]),
            json!(["windows", "sound"]),
            json!(["apps", "apps"]),
            json!(["apps", "camera"]),
            json!(["apps", 3]),
            json!("apps"),
            json!({ "apps": true }),
            json!(null),
        ] {
            assert_eq!(check(&bad), None, "{bad}");
        }
        assert_eq!(effective(None), ALL);
        assert_eq!(effective(Some(&json!(["x"]))), ALL);
        assert_eq!(effective(Some(&json!(["pc", "apps"]))), ["pc", "apps"]);
    }
}
