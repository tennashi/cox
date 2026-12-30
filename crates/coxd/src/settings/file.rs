//! `settings.json` itself: what it holds as a key, read and written
//! with the rest of what the human wrote in it left as it was.

use std::fs;
use std::io;
use std::path::Path;

use anyhow::{Context as _, bail};
use cox_core::storage::Kept;
use serde_json::{Map, Value};

/// What this Cox's `settings.json` holds as `key`, as it is written, if
/// it holds it.
#[must_use]
pub fn kept(key: &str) -> Option<Value> {
    let file = cox_core::storage::path(Kept::Settings)?;
    let mut settings: Map<String, Value> = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    settings.remove(key).filter(|value| !value.is_null())
}

/// Keeps `value` as `key` in this Cox's `settings.json`, or takes `key`
/// out with none, leaving the rest of what it holds as it was.
///
/// # Errors
///
/// When Cox has no place to keep it, or the file cannot be read as
/// settings or written.
pub fn keep(key: &str, value: Option<Value>) -> anyhow::Result<()> {
    let file = cox_core::storage::path(Kept::Settings)
        .context("there is no place to keep the settings")?;
    keep_in(&file, key, value)
}

/// What this Cox's `settings.json` holds as `inner` of the object it
/// holds as `key`, as `chats` of `standing`, if it holds it.
#[must_use]
pub fn kept_within(key: &str, inner: &str) -> Option<Value> {
    let Value::Object(mut within) = kept(key)? else {
        return None;
    };
    within.remove(inner).filter(|value| !value.is_null())
}

/// Keeps `value` as `inner` of the object this Cox's `settings.json`
/// holds as `key`, or takes `inner` out with none, and `key` with it
/// once it holds nothing else, leaving the rest as it was.
///
/// # Errors
///
/// When Cox has no place to keep it, or the file cannot be read as
/// settings or written.
pub fn keep_within(key: &str, inner: &str, value: Option<Value>) -> anyhow::Result<()> {
    keep(key, within(kept(key), inner, value))
}

/// `kept`, what the settings hold as a key, with `value` as `inner` of
/// it, or without `inner`: none once it holds nothing.
fn within(kept: Option<Value>, inner: &str, value: Option<Value>) -> Option<Value> {
    let mut within = match kept {
        Some(Value::Object(within)) => within,
        _ => Map::new(),
    };
    match value {
        Some(value) => {
            within.insert(inner.to_owned(), value);
        }
        None => {
            within.remove(inner);
        }
    }
    (!within.is_empty()).then_some(Value::Object(within))
}

/// Keeps `value` as `key` of `file`, or takes `key` out with none,
/// leaving the rest of what it holds as it was.
///
/// # Errors
///
/// When `file` cannot be read as an object of settings, as when the human
/// left a mistake in it, which leaves it as it is, or it cannot be written.
pub(super) fn keep_in(file: &Path, key: &str, value: Option<Value>) -> anyhow::Result<()> {
    let mut settings = read_in(file)?;
    match value {
        Some(value) => {
            settings.insert(key.to_owned(), value);
        }
        None => {
            settings.remove(key);
        }
    }
    write_in(file, settings)
}

/// The settings `file` holds, or none when it is not there.
///
/// # Errors
///
/// When `file` cannot be read as an object of settings, as when the human
/// left a mistake in it.
pub(super) fn read_in(file: &Path) -> anyhow::Result<Map<String, Value>> {
    match fs::read(file) {
        Ok(bytes) => {
            let read = serde_json::from_slice(&bytes)
                .with_context(|| format!("{} is not JSON, so it is left as it is", file.display()));
            let Value::Object(settings) = read? else {
                bail!(
                    "{} is not an object of settings, so it is left as it is",
                    file.display()
                );
            };
            Ok(settings)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Map::new()),
        Err(error) => Err(error).with_context(|| format!("reading {}", file.display())),
    }
}

/// Writes `settings` as what `file` holds.
pub(super) fn write_in(file: &Path, settings: Map<String, Value>) -> anyhow::Result<()> {
    cox_core::storage::write_json(file, &Value::Object(settings))
        .with_context(|| format!("writing {}", file.display()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{keep_in, within};
    use crate::testing::TempDir;

    #[test]
    fn a_setting_kept_leaves_the_others_as_they_were() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        std::fs::write(
            &file,
            r#"{"agent": "Claude", "wiki": "~/notes", "raw": "~/raw",
                "phone": {"tailscale": false}, "translation": {"language": "Japanese"}}"#,
        )
        .unwrap();

        keep_in(&file, "home", Some("/work".into())).unwrap();
        let kept: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(
            kept,
            serde_json::json!({"agent": "Claude", "wiki": "~/notes", "raw": "~/raw",
                "phone": {"tailscale": false}, "translation": {"language": "Japanese"},
                "home": "/work"})
        );
    }

    #[test]
    fn a_settings_file_that_cannot_be_read_is_left_as_the_human_wrote_it() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        for written in [
            "{\"agent\": \"Claude\", \"wiki\": \"~/notes\",}\n",
            "[\"agent\", \"Claude\"]\n",
        ] {
            std::fs::write(&file, written).unwrap();
            let kept = keep_in(&file, "home", Some("/work".into()));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
            let error = format!("{:#}", kept.unwrap_err());
            assert!(error.contains("settings.json"), "{error}");
        }
    }

    #[test]
    fn a_value_within_a_key_is_kept_beside_the_rest_and_takes_the_key_out_with_it() {
        let kept = Some(json!({"endpoint": "http://127.0.0.1:4318", "logs": false}));
        assert_eq!(
            within(kept.clone(), "interval", Some(json!(30))),
            Some(json!({"endpoint": "http://127.0.0.1:4318", "logs": false, "interval": 30}))
        );
        assert_eq!(
            within(kept, "endpoint", None),
            Some(json!({"logs": false})),
            "the rest of the key stays"
        );
        assert_eq!(within(Some(json!({"chats": false})), "chats", None), None);
        assert_eq!(
            within(Some(json!(true)), "chats", Some(json!(false))),
            Some(json!({"chats": false})),
            "what is no object makes way"
        );
        assert_eq!(within(None, "chats", None), None);
    }
}
