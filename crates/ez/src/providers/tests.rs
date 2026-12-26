use super::{Configured, adapter, connect, target};
use crate::provider_key::NoKey;
use ez_core::Config;
use ez_models::{ApiFormat, Catalog, ModelEntry, ProviderEntry};
use ez_protocol::ModelId;
use ez_tools::Environment;

#[test]
fn a_refused_address_is_not_repeated_with_its_password() {
    for address in ["http://me:hunter2@models.example/v1", "http://me:hunter2@:bad"] {
        let key = Some("key".to_owned());
        let refused = adapter("lab", Some(address), ApiFormat::Chat, &Environment::default(), key);
        let message = refused.err().map(|error| error.to_string());
        assert!(message.is_some_and(|text| text.contains("lab") && !text.contains("hunter2")));
    }
}

#[test]
fn an_unknown_provider_never_gets_another_ones_address() {
    let env = Environment::default();
    let missing = adapter("nobody-knows-this", None, ApiFormat::Chat, &env, None)
        .err()
        .map(|error| error.to_string());
    assert!(missing.is_some_and(|text| text.contains("does not know where nobody-knows-this is")));
    assert!(
        adapter(
            "nobody-knows-this",
            Some("http://127.0.0.1:9/v1"),
            ApiFormat::Chat,
            &env,
            None
        )
        .is_ok()
    );
    assert!(adapter("ollama", Some("http://localhost:11434/v1"), ApiFormat::Chat, &env, None).is_ok());
}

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
    }
}

#[test]
fn a_server_that_keeps_its_window_to_itself_leaves_the_configured_one() {
    let cfg = Config {
        provider: "lab".to_owned(),
        model: "m".to_owned(),
        base_url: Some("http://127.0.0.1:9/v1".to_owned()),
        context_window: Some(32_768),
        ..Config::default()
    };
    let model = ModelId {
        provider: "lab".to_owned(),
        id: "m".to_owned(),
    };
    let mut catalog = Catalog::default();
    let compacts = |catalog: &Catalog| {
        connect(&model, &Configured::new(&cfg), catalog, &Environment::default(), None)
            .ok()
            .and_then(|connected| connected.limits.compact_at)
    };
    let unlisted = compacts(&catalog);
    assert!(unlisted.is_some());
    catalog.merge(vec![entry(&model)]);
    assert_eq!(compacts(&catalog), unlisted);
}

#[test]
fn a_longer_reply_leaves_more_room_free() {
    let mut catalog = Catalog::builtin();
    let model = ModelId {
        provider: "anthropic".to_owned(),
        id: "large".to_owned(),
    };
    catalog.merge(vec![ModelEntry {
        context_window: 1_000_000,
        max_output: Some(10_000),
        ..entry(&model)
    }]);
    let compacts = |max_output: Option<u64>| {
        let mut cfg = Config::default();
        let mut provider = ez_core::ProviderConfig::default();
        let spec = provider.models.entry(model.id.clone()).or_default();
        spec.max_output = max_output;
        cfg.providers.insert(model.provider.clone(), provider);
        let key = Some("key".to_owned());
        connect(&model, &Configured::new(&cfg), &catalog, &Environment::default(), key)
            .ok()
            .and_then(|connected| connected.limits.compact_at)
    };
    assert!(compacts(Some(200_000)) < compacts(None));
}

#[test]
fn a_known_address_without_a_key_says_which_provider_needs_one() {
    let refused = adapter(
        "nobody-knows-this",
        Some("https://models.invalid/v1"),
        ApiFormat::Chat,
        &Environment::default(),
        None,
    );
    let missing = refused.err().and_then(|error| error.downcast::<NoKey>().ok());
    assert_eq!(
        missing.map(|error| error.provider).as_deref(),
        Some("nobody-knows-this")
    );
}

#[test]
fn a_missing_key_names_the_variable_the_user_chose() {
    let mut cfg = Config::default();
    let own = r#"{"base_url":"https://models.invalid/v1","key_env":"MY_KEY"}"#;
    cfg.providers
        .extend(serde_json::from_str(own).ok().map(|entry| ("acme".to_owned(), entry)));
    let model = ModelId {
        provider: "acme".to_owned(),
        id: "small".to_owned(),
    };
    let refused = connect(
        &model,
        &Configured::new(&cfg),
        &Catalog::default(),
        &Environment::default(),
        None,
    );
    let said = refused.err().map(|error| error.to_string()).unwrap_or_default();
    assert!(said.ends_with("or export MY_KEY."), "{said}");
}

#[test]
fn bedrock_without_an_address_takes_its_key() {
    let env = Environment::default();
    let with = |key: Option<&str>| adapter("bedrock", None, ApiFormat::Bedrock, &env, key.map(str::to_owned));
    assert!(with(Some("a-key")).is_ok());
    assert!(with(None).err().is_some_and(|error| error.is::<NoKey>()));
}

#[test]
fn the_screen_and_compaction_use_the_same_configured_window() {
    use ez_core::{ProviderConfig, ProviderModelConfig};
    use ez_models::Thinks;
    use ez_tui::{AppState, Screen};

    let entry = |provider: &str, id: &str, context_window: u64| ModelEntry {
        provider: provider.to_owned(),
        id: id.to_owned(),
        label: id.to_owned(),
        address: None,
        format: None,
        context_window,
        input_per_million: None,
        output_per_million: None,
        cache_read_per_million: None,
        cache_write_per_million: None,
        local: false,
        supports_tools: true,
        max_input: None,
        reads_images: None,
        max_output: None,
        thinks: Thinks::default(),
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
            catalog.merge(vec![entry(provider, id, listed)]);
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
        state.own_model = Some(entry(provider, id, top.unwrap_or(0)));
        state.catalog = catalog.clone();
        state.keep_own_model();
        assert_eq!(state.context_window(), expected, "screen {provider}/{id}");
        let connected = connect(
            &model,
            &Configured::new(&cfg),
            &catalog,
            &Environment::default(),
            Some("key".to_owned()),
        );
        let used = connected.ok().and_then(|connected| connected.limits.compact_at);
        assert_eq!(
            used,
            expected.and_then(|window| ez_models::compact_at(window, None, None)),
            "compaction {provider}/{id}"
        );
    }
}

fn provider_entry(id: &str, address: &str, format: ApiFormat) -> ProviderEntry {
    ProviderEntry {
        id: id.to_owned(),
        name: id.to_owned(),
        address: Some(address.to_owned()),
        format,
        key_env: None,
        docs: None,
    }
}

#[test]
fn a_model_route_overrides_its_providers_route() {
    let model = ModelId {
        provider: "lab".to_owned(),
        id: "m".to_owned(),
    };
    for (format, address) in [
        (ApiFormat::Anthropic, "https://anthropic.example/v1"),
        (ApiFormat::Gemini, "https://gemini.example/v1beta"),
        (ApiFormat::Responses, "https://responses.example/v1"),
        (ApiFormat::Chat, "https://chat.example/v1"),
        (ApiFormat::Mistral, "https://mistral.example/v1"),
    ] {
        let mut catalog = Catalog::builtin();
        catalog.merge_providers(vec![provider_entry(
            "lab",
            "https://provider.example/v1",
            ApiFormat::Chat,
        )]);
        catalog.merge(vec![ModelEntry {
            address: Some(address.to_owned()),
            format: Some(format),
            ..entry(&model)
        }]);
        let configured = Configured::new(&Config::default());
        let resolved = target(&model, &configured, &catalog);
        assert_eq!(resolved.ok(), Some((Some(address.to_owned()), format)), "{format:?}");
        let connected = connect(
            &model,
            &configured,
            &catalog,
            &Environment::default(),
            Some("key".to_owned()),
        );
        assert!(connected.is_ok(), "{format:?}");
    }
}

#[test]
fn the_provider_route_is_the_fallback_and_unlisted_models_still_route() {
    let model = ModelId {
        provider: "lab".to_owned(),
        id: "m".to_owned(),
    };
    let mut catalog = Catalog::builtin();
    catalog.merge_providers(vec![provider_entry(
        "lab",
        "https://provider.example/v1",
        ApiFormat::Mistral,
    )]);
    let configured = Configured::new(&Config::default());
    assert_eq!(
        target(&model, &configured, &catalog).ok(),
        Some((Some("https://provider.example/v1".to_owned()), ApiFormat::Mistral))
    );
    catalog.merge(vec![entry(&model)]);
    assert_eq!(
        target(&model, &configured, &catalog).ok(),
        Some((Some("https://provider.example/v1".to_owned()), ApiFormat::Mistral))
    );
    let listed = ModelId {
        provider: "anthropic".to_owned(),
        id: "not-in-the-list".to_owned(),
    };
    assert_eq!(
        target(&listed, &configured, &catalog).ok(),
        Some((Some("https://api.anthropic.com/v1".to_owned()), ApiFormat::Anthropic))
    );
}

#[test]
fn user_config_address_and_format_win_over_catalog_metadata() {
    let model = ModelId {
        provider: "lab".to_owned(),
        id: "m".to_owned(),
    };
    let mut catalog = Catalog::builtin();
    catalog.merge_providers(vec![provider_entry(
        "lab",
        "https://provider.example/v1",
        ApiFormat::Chat,
    )]);
    catalog.merge(vec![ModelEntry {
        address: Some("https://model.example/v1".to_owned()),
        format: Some(ApiFormat::Gemini),
        ..entry(&model)
    }]);
    let mut cfg = Config::default();
    cfg.providers.insert(
        "lab".to_owned(),
        ez_core::ProviderConfig {
            base_url: Some("https://mine.example/v1".to_owned()),
            format: Some(ApiFormat::Anthropic),
            ..Default::default()
        },
    );
    assert_eq!(
        target(&model, &Configured::new(&cfg), &catalog).ok(),
        Some((Some("https://mine.example/v1".to_owned()), ApiFormat::Anthropic))
    );
    if let Some(entry) = cfg.providers.get_mut("lab") {
        entry.format = None;
    }
    assert_eq!(
        target(&model, &Configured::new(&cfg), &catalog).ok(),
        Some((Some("https://mine.example/v1".to_owned()), ApiFormat::Gemini))
    );
}

#[test]
fn the_catalog_key_variable_names_a_missing_key_and_config_key_env_wins() {
    let mut catalog = Catalog::builtin();
    let mut provider = provider_entry("acme", "https://acme.example/v1", ApiFormat::Chat);
    provider.key_env = Some("ACME_LISTED_API_KEY".to_owned());
    catalog.merge_providers(vec![provider]);
    let model = ModelId {
        provider: "acme".to_owned(),
        id: "m".to_owned(),
    };
    let refused = connect(
        &model,
        &Configured::new(&Config::default()),
        &catalog,
        &Environment::default(),
        None,
    );
    let said = refused.err().map(|error| error.to_string()).unwrap_or_default();
    assert!(said.ends_with("or export ACME_LISTED_API_KEY."), "{said}");
    let mut cfg = Config::default();
    cfg.providers.insert(
        "acme".to_owned(),
        ez_core::ProviderConfig {
            key_env: Some("MY_KEY".to_owned()),
            ..Default::default()
        },
    );
    let refused = connect(&model, &Configured::new(&cfg), &catalog, &Environment::default(), None);
    let said = refused.err().map(|error| error.to_string()).unwrap_or_default();
    assert!(said.ends_with("or export MY_KEY."), "{said}");
}
