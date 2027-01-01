//! What can be chosen for a session in the editor: the mode and the model.

use std::collections::{BTreeMap, BTreeSet};

use ez_core::oauth_tokens::load_oauth_tokens;
use ez_core::secrets::KeychainStore;
use ez_protocol::{Config, Environment, ModelId, ModelList, PermissionMode};
use ez_server::{key_variable_with, saved_keys};
use ez_tui::modes::{MODES, spec};
use serde_json::{Value, json};

/// Who can be asked for models.
pub(super) struct Providers {
    /// Those in the settings, and those with a key in the keychain.
    known: BTreeSet<String>,
    /// Custom `key_env` overrides from config, by provider name.
    key_envs: BTreeMap<String, String>,
    env: Environment,
}

impl Providers {
    pub(super) fn new(cfg: &Config, env: Environment) -> Self {
        let mut known: BTreeSet<String> = [&cfg.provider]
            .into_iter()
            .filter(|name| !name.is_empty())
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
        let key_envs = cfg
            .providers
            .iter()
            .filter_map(|(name, settings)| Some((name.clone(), settings.key_env.clone()?)))
            .collect();
        Self { known, key_envs, env }
    }

    fn can_be_used(&self, name: &str, list: &ModelList) -> bool {
        if self.known.contains(name) {
            return true;
        }
        if name == "gemini" {
            return false;
        }
        let own = self.key_envs.get(name).map(String::as_str);
        let listed = list.provider(name).and_then(|entry| entry.key_env.as_deref());
        let variable = key_variable_with(name, own, listed, &self.env);
        KeychainStore::key_in_env_with(name, variable.as_deref(), |name| self.env.get(name)).is_some()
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
    use std::collections::{BTreeMap, BTreeSet};

    use ez_protocol::{ApiFormat, Environment, ModelEntry, ModelId, ModelList, PermissionMode, ProviderEntry};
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
                key_envs: BTreeMap::new(),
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

    #[test]
    fn alternate_env_vars_and_custom_key_env_are_detected_without_gemini_alias() {
        let entry = |provider: &str, id: &str| ModelEntry {
            provider: provider.to_owned(),
            id: id.to_owned(),
            label: id.to_owned(),
            address: None,
            format: None,
            context_window: 1000,
            input_per_million: None,
            output_per_million: None,
            cache_read_per_million: None,
            cache_write_per_million: None,
            local: false,
            supports_tools: true,
            max_input: None,
            reads_images: None,
            max_output: None,
            thinks: Default::default(),
            released: None,
        };
        let mut models = ModelList::default();
        models.merge(vec![
            entry("google", "gemini-2.5"),
            entry("gemini", "gemini-dup"),
            entry("vercel", "v-1"),
            entry("acme", "a-1"),
        ]);
        let providers = std::sync::Arc::make_mut(&mut models.providers);
        providers.insert(
            "google".to_owned(),
            ProviderEntry {
                id: "google".to_owned(),
                name: "Google".to_owned(),
                address: None,
                format: ApiFormat::Gemini,
                key_env: Some("GOOGLE_API_KEY".to_owned()),
                docs: None,
            },
        );
        providers.insert(
            "vercel".to_owned(),
            ProviderEntry {
                id: "vercel".to_owned(),
                name: "Vercel AI Gateway".to_owned(),
                address: None,
                format: ApiFormat::Chat,
                key_env: Some("AI_GATEWAY_API_KEY".to_owned()),
                docs: None,
            },
        );
        let choice = Choice {
            mode: PermissionMode::Build,
            model: ModelId {
                provider: "google".to_owned(),
                id: "gemini-2.5".to_owned(),
            },
            models,
            providers: Providers {
                known: BTreeSet::new(),
                key_envs: BTreeMap::from([("acme".to_owned(), "CUSTOM_ACME_KEY".to_owned())]),
                env: Environment::from(vec![
                    ("GEMINI_API_KEY".to_owned(), "g-key".to_owned()),
                    ("VERCEL_API_KEY".to_owned(), "v-key".to_owned()),
                    ("CUSTOM_ACME_KEY".to_owned(), "a-key".to_owned()),
                ]),
            },
        };
        let names = offered(&choice);
        assert!(names.contains(&"google/gemini-2.5".to_owned()), "{names:?}");
        assert!(names.contains(&"vercel/v-1".to_owned()), "{names:?}");
        assert!(names.contains(&"acme/a-1".to_owned()), "{names:?}");
        assert!(!names.contains(&"gemini/gemini-dup".to_owned()), "{names:?}");
    }
}
