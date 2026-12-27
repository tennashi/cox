//! The agents the human turned off, which Cox then offers to no one to
//! choose (see [`super::Agents::offered`]), though a chat that talks to
//! one goes on talking to it. `settings.json` keeps them by their ids, as
//! `"agents_off": ["registry:gemini"]`, and keeps no such key while every
//! agent is on, as each is until it is turned off.

use std::collections::BTreeSet;

use serde_json::Value;

/// What `settings.json` keeps them as.
const KEY: &str = "agents_off";

/// The ids of the agents the human turned off.
#[must_use]
pub fn agents_off() -> BTreeSet<String> {
    off_in(crate::settings::kept(KEY).as_ref())
}

/// Turns the agent kept as `id` off, or, with `off` false, on again.
///
/// # Errors
///
/// When `settings.json` cannot be read as settings or written.
pub fn set_agent_off(id: &str, off: bool) -> anyhow::Result<()> {
    let mut ids = agents_off();
    let changed = if off {
        ids.insert(id.to_owned())
    } else {
        ids.remove(id)
    };
    if !changed {
        return Ok(());
    }
    let kept = (!ids.is_empty()).then(|| Value::from_iter(ids));
    crate::settings::keep(KEY, kept)
}

/// The ids in `kept`, what `settings.json` keeps of the agents turned
/// off.
fn off_in(kept: Option<&Value>) -> BTreeSet<String> {
    kept.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_turned_off_is_kept_so_until_it_is_turned_on() {
        crate::testing::scratch::data();
        assert_eq!(agents_off(), BTreeSet::new());
        assert_eq!(crate::settings::kept(KEY), None);

        set_agent_off("registry:gemini", true).unwrap();
        set_agent_off("Mine", true).unwrap();
        set_agent_off("Mine", true).unwrap();
        assert_eq!(
            crate::settings::kept(KEY),
            Some(serde_json::json!(["Mine", "registry:gemini"]))
        );
        assert_eq!(
            agents_off(),
            BTreeSet::from(["Mine".to_owned(), "registry:gemini".to_owned()])
        );

        set_agent_off("Mine", false).unwrap();
        assert_eq!(agents_off(), BTreeSet::from(["registry:gemini".to_owned()]));
        // With every agent on again, the key is gone.
        set_agent_off("registry:gemini", false).unwrap();
        assert_eq!(crate::settings::kept(KEY), None);
    }
}
