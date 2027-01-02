//! What ez opens with.

use ez_core::secrets::KeychainStore;
use ez_models::{Catalog, default_catalog_cache_path};
use ez_protocol::{Config, Environment, ModelEntry};
use ez_tui::Screen;
use ez_tui::store::SetupRow;

use ez_server::saved_keys;

/// The screen to open, and the question in case that is setup. Whoever has seen setup but has nothing to talk to yet
/// goes straight to the model.
pub(crate) fn first_screen(cfg: &Config, env: &Environment) -> (Screen, SetupRow) {
    if !cfg.onboarded {
        (Screen::Onboarding, SetupRow::Look)
    } else if has_provider(cfg, env) {
        (Screen::Home, SetupRow::Look)
    } else {
        (Screen::Onboarding, SetupRow::Model)
    }
}

/// Whether there is a model, a provider or a key to begin with.
fn has_provider(cfg: &Config, env: &Environment) -> bool {
    if !cfg.model.is_empty() || !cfg.providers.is_empty() || !saved_keys().is_empty() {
        return true;
    }
    can_answer(&Catalog::load(default_catalog_cache_path().as_deref(), None), env)
}

/// Whether a server on this computer has models, or the environment a key.
fn can_answer(catalog: &Catalog, env: &Environment) -> bool {
    catalog.local_models().any(|entry| entry.local)
        || catalog.list.providers.iter().any(|(name, entry)| {
            let has_key = |variable| KeychainStore::key_in_env_with(name, variable, |name| env.get(name)).is_some();
            has_key(None) || has_key(entry.key_env.as_deref())
        })
}

/// The model of the settings as the list of models would have it, for when that does not know it.
pub(crate) fn own_model(cfg: &Config) -> ModelEntry {
    ModelEntry {
        provider: cfg.provider.clone(),
        id: cfg.model.clone(),
        label: cfg.model.clone(),
        address: None,
        format: None,
        context_window: cfg.context_window.unwrap_or(0),
        input_per_million: None,
        output_per_million: None,
        cache_read_per_million: None,
        cache_write_per_million: None,
        local: false,
        supports_tools: true,
        max_input: None,
        reads_images: None,
        max_output: None,
        thinks: ez_protocol::Thinks::default(),
        released: None,
    }
}

#[cfg(test)]
mod tests {
    use ez_models::Catalog;
    use ez_protocol::{Config, Environment};
    use ez_tui::Screen;
    use ez_tui::store::SetupRow;

    use super::{can_answer, first_screen};

    #[test]
    fn a_local_model_is_enough_to_begin_with() {
        let (mut catalog, no_keys) = (Catalog::builtin(), Environment::from(Vec::new()));
        assert!(!can_answer(&catalog, &no_keys));
        let model =
            r#"{"provider":"ollama","id":"m","label":"m","context_window":0,"local":true,"supports_tools":true}"#;
        catalog.set_local(serde_json::from_str(model).into_iter().collect(), None);
        assert!(can_answer(&catalog, &no_keys));
    }

    #[test]
    fn setup_opens_until_it_was_seen_and_home_from_then_on() {
        let env = Environment::from(vec![("OPENAI_API_KEY".to_owned(), "sk-test".to_owned())]);
        let new = Config::default();
        assert_eq!(first_screen(&new, &env), (Screen::Onboarding, SetupRow::Look));
        let seen = Config {
            onboarded: true,
            ..Config::default()
        };
        assert_eq!(first_screen(&seen, &env).0, Screen::Home);
        let with_model = Config {
            model: "m".to_owned(),
            ..seen
        };
        assert_eq!(
            first_screen(&with_model, &Environment::from(Vec::new())).0,
            Screen::Home
        );
    }
}
