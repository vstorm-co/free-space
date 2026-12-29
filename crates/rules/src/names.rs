//! Names and reasons that come from the rules are English. Other languages are
//! dictionaries keyed by the English text, shared with the window.

use std::{borrow::Cow, collections::HashMap, sync::LazyLock};

/// A broken file gives an empty dictionary, so English shows; a test guards the file.
static POLISH: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../locales/pl.json")).unwrap_or_default());

/// The Polish form of a rule's name or reason, or the same text when there is none.
pub fn polish(text: &str) -> Cow<'_, str> {
    if let Some(found) = POLISH.get(text) {
        return Cow::Borrowed(found);
    }
    // A volume without a name of its own is shown as `volume 0123456789ab`.
    match (text.strip_prefix("volume "), POLISH.get("volume")) {
        (Some(id), Some(volume)) => Cow::Owned(format!("{volume} {id}")),
        _ => Cow::Borrowed(text),
    }
}

#[cfg(test)]
mod tests {
    use super::{POLISH, polish};
    use crate::Catalog;

    #[test]
    fn every_rule_has_a_polish_name_and_reason() {
        let catalog = Catalog::built_in().unwrap();
        for rule in &catalog.known {
            for text in [Some(&rule.name), rule.cost.as_ref()].into_iter().flatten() {
                assert!(POLISH.contains_key(text), "missing in pl.json: {text}");
            }
        }
        assert_eq!(polish("volume 0123456789ab"), "wolumen 0123456789ab");
        assert_eq!(polish("my-folder"), "my-folder");
    }
}
