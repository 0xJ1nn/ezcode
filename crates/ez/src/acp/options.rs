//! What can be chosen for a session in the editor: the mode and the model.

use std::collections::{BTreeMap, BTreeSet};

use ez_core::oauth_tokens::load_oauth_tokens;
use ez_core::secrets::KeychainStore;
use ez_protocol::{Config, Environment, ModelId, ModelList, PermissionMode};
use ez_server::saved_keys;
use ez_tui::modes::{MODES, spec};
use serde_json::{Value, json};

/// Who can be asked for models.
pub(super) struct Providers {
    /// Those in the settings, and those with a key in the keychain.
    known: BTreeSet<String>,
    env: Environment,
}

impl Providers {
    pub(super) fn new(cfg: &Config, env: Environment) -> Self {
        let mut known: BTreeSet<String> = [&cfg.provider]
            .into_iter()
            .chain(cfg.providers.keys())
            .cloned()
            .chain(saved_keys())
            .collect();
        for oauth_provider in ["openai", "google"] {
            if load_oauth_tokens(&KeychainStore, oauth_provider)
                .ok()
                .flatten()
                .is_some()
            {
                known.insert(oauth_provider.to_owned());
            }
        }
        Self { known, env }
    }

    fn can_be_used(&self, name: &str, list: &ModelList) -> bool {
        let variable = || list.provider(name).and_then(|entry| entry.key_env.as_deref());
        self.known.contains(name)
            || KeychainStore::key_in_env_with(name, variable(), |name| self.env.get(name)).is_some()
    }
}

/// What is chosen, and what there is to choose from.
pub(super) struct Choice {
    pub(super) mode: PermissionMode,
    pub(super) model: ModelId,
    pub(super) models: ModelList,
    pub(super) providers: Providers,
}

/// The name of a mode in messages, as in the settings and on the command line.
fn mode_id(mode: PermissionMode) -> String {
    spec(mode).name.to_lowercase()
}

/// The mode an editor names.
pub(super) fn read_mode(id: &str) -> Option<PermissionMode> {
    MODES.iter().map(|spec| spec.mode).find(|mode| mode_id(*mode) == id)
}

impl Choice {
    /// The options, as an answer or an update has them.
    pub(super) fn options(&self) -> Value {
        let modes = MODES.iter().map(|spec| {
            let id = mode_id(spec.mode);
            json!({ "value": id, "name": spec.name, "description": spec.note })
        });
        json!([
            {
                "id": "mode", "name": "Mode", "category": "mode", "type": "select",
                "currentValue": mode_id(self.mode), "options": modes.collect::<Vec<_>>(),
            },
            {
                "id": "model", "name": "Model", "category": "model", "type": "select",
                "currentValue": self.model.to_string(), "options": self.models_by_provider(),
            },
        ])
    }

    /// The modes, for an editor that knows only them.
    pub(super) fn modes(&self) -> Value {
        let modes = MODES.iter().map(|spec| {
            let id = mode_id(spec.mode);
            json!({ "id": id, "name": spec.name, "description": spec.note })
        });
        json!({ "currentModeId": mode_id(self.mode), "availableModes": modes.collect::<Vec<_>>() })
    }

    /// The model an editor names, when it is one of those it was given.
    pub(super) fn read_model(&self, id: &str) -> Option<ModelId> {
        if self.model.to_string() == id {
            return Some(self.model.clone());
        }
        let entry = self
            .models
            .entries
            .values()
            .find(|entry| entry.model_id().to_string() == id)?;
        let usable = entry.local || self.providers.can_be_used(&entry.provider, &self.models);
        usable.then(|| entry.model_id())
    }

    fn models_by_provider(&self) -> Vec<Value> {
        let mut groups: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        let mut usable: BTreeMap<&str, bool> = BTreeMap::new();
        let mut has_current = false;
        for entry in self.models.entries.values() {
            let provider = entry.provider.as_str();
            let reached = *usable
                .entry(provider)
                .or_insert_with(|| self.providers.can_be_used(provider, &self.models));
            if entry.local || reached {
                let id = entry.model_id();
                has_current |= id == self.model;
                let model = json!({ "value": id.to_string(), "name": entry.label });
                groups.entry(provider).or_default().push(model);
            }
        }
        if !has_current {
            let own = json!({ "value": self.model.to_string(), "name": self.model.id });
            groups.entry(&self.model.provider).or_default().insert(0, own);
        }
        let group = |(provider, models): (&str, Vec<Value>)| {
            let name = self.models.provider(provider).map_or(provider, |entry| &entry.name);
            json!({ "group": provider, "name": name, "options": models })
        };
        groups.into_iter().map(group).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ez_protocol::{Environment, ModelEntry, ModelId, ModelList, PermissionMode};
    use serde_json::{Value, json};

    use super::{Choice, Providers, read_mode};

    fn choice(known: &[&str], env: Vec<(String, String)>) -> Choice {
        let entry = |provider: &str, id: &str, local: bool| {
            json!({ "provider": provider, "id": id, "label": id.to_uppercase(), "context_window": 0,
                "local": local, "supports_tools": true })
        };
        let entries = json!([
            entry("openai", "o", false),
            entry("lab", "l", false),
            entry("ollama", "q", true)
        ]);
        let mut models = ModelList::default();
        models.merge(serde_json::from_value::<Vec<ModelEntry>>(entries).unwrap_or_default());
        Choice {
            mode: PermissionMode::Build,
            model: ModelId {
                provider: "lab".to_owned(),
                id: "own".to_owned(),
            },
            models,
            providers: Providers {
                known: known.iter().map(|name| (*name).to_owned()).collect::<BTreeSet<_>>(),
                env: Environment::from(env),
            },
        }
    }

    fn offered(choice: &Choice) -> Vec<String> {
        let options = choice.options();
        let groups = options[1]["options"].as_array().cloned().unwrap_or_default();
        let models = groups
            .iter()
            .flat_map(|group| group["options"].as_array().cloned().unwrap_or_default());
        let name = |model: Value| model["value"].as_str().map(str::to_owned);
        models.filter_map(name).collect()
    }

    #[test]
    fn models_that_can_be_asked_are_offered_and_the_current_one_always() {
        let without = choice(&["lab"], Vec::new());
        assert_eq!(offered(&without), ["lab/own", "lab/l", "ollama/q"]);
        assert_eq!(without.read_model("openai/o"), None);
        assert!(without.read_model("lab/own").is_some());
        let with = choice(&["lab"], vec![("OPENAI_API_KEY".to_owned(), "a-key".to_owned())]);
        assert_eq!(offered(&with), ["lab/own", "lab/l", "ollama/q", "openai/o"]);
        assert!(with.read_model("openai/o").is_some());
    }

    #[test]
    fn modes_have_the_names_of_the_command_line() {
        let choice = choice(&[], Vec::new());
        assert_eq!(choice.modes()["currentModeId"], "build");
        assert_eq!(choice.options()[0]["currentValue"], "build");
        assert_eq!(read_mode("bypass"), Some(PermissionMode::Bypass));
        assert_eq!(read_mode("yolo"), None);
    }
}
