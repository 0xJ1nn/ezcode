//! The window a model has on screen is the one its sessions are compacted by.

use ez_models::{Catalog, Provider};
use ez_protocol::{Config, Environment, ModelEntry, ModelId, ProviderConfig, ProviderModelConfig};
use ez_server::{Configured, connect};
use ez_tui::{AppState, Screen};

/// A listed model nothing is known about.
fn entry(model: &ModelId) -> ModelEntry {
    ModelEntry {
        provider: model.provider.clone(),
        id: model.id.clone(),
        label: String::new(),
        address: None,
        format: None,
        context_window: 0,
        input_per_million: None,
        output_per_million: None,
        cache_read_per_million: None,
        cache_write_per_million: None,
        local: false,
        supports_tools: false,
        max_input: None,
        reads_images: None,
        max_output: None,
        thinks: Default::default(),
        released: None,
    }
}

#[test]
fn the_screen_and_compaction_use_the_same_configured_window() {
    let listed_entry = |provider: &str, id: &str, context_window: u64| ModelEntry {
        label: id.to_owned(),
        context_window,
        supports_tools: true,
        ..entry(&ModelId {
            provider: provider.to_owned(),
            id: id.to_owned(),
        })
    };
    let cases = [
        ("acme", "known", 100_000, false, Some(42_000), None),
        ("acme", "unknown", 0, false, Some(42_000), None),
        ("ollama", "local", 40_960, true, Some(32_000), None),
        ("acme", "known", 100_000, false, None, Some(30_000)),
        ("acme", "unknown", 0, false, None, Some(30_000)),
        ("ollama", "local", 40_960, true, None, Some(30_000)),
    ];
    for (provider, id, listed, local, top, nested) in cases {
        let model = ModelId {
            provider: provider.to_owned(),
            id: id.to_owned(),
        };
        let mut catalog = Catalog::default();
        if listed > 0 {
            catalog.list.merge(vec![listed_entry(provider, id, listed)]);
        }
        let mut cfg = Config {
            provider: provider.to_owned(),
            model: id.to_owned(),
            context_window: top,
            ..Config::default()
        };
        cfg.providers.insert(
            provider.to_owned(),
            ProviderConfig {
                base_url: Some(if local {
                    "http://localhost:11434/v1".to_owned()
                } else {
                    "https://models.example/v1".to_owned()
                }),
                models: [(
                    id.to_owned(),
                    ProviderModelConfig {
                        context_window: nested,
                        max_output: None,
                    },
                )]
                .into(),
                ..Default::default()
            },
        );
        let expected = nested
            .or(top)
            .filter(|window| *window > 0)
            .or((listed > 0).then_some(listed));
        let mut state = AppState::new(Screen::Session, "/work", model.clone());
        state.provider_configs = cfg.providers.clone();
        state.own_model = Some(listed_entry(provider, id, top.unwrap_or(0)));
        state.catalog = catalog.list.clone();
        state.keep_own_model();
        assert_eq!(state.context_window(), expected, "screen {provider}/{id}");
        let connected = connect(
            &model,
            &Configured::new(&cfg),
            &catalog,
            &Environment::default(),
            Some("key".to_owned()),
        );
        let used = connected.ok().and_then(|connected| connected.limits().compact_at);
        assert_eq!(
            used,
            expected.and_then(|window| ez_models::compact_at(window, None, None)),
            "compaction {provider}/{id}"
        );
    }
}
