use super::{CATALOG_CHECK, is_fresh, parse_list, parse_models_dev_json, save};
use crate::catalog::Catalog;

#[test]
fn a_missing_copy_is_not_fresh_and_a_new_one_is() {
    let path = std::env::temp_dir().join(format!("ez-catalog-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    assert!(!is_fresh(&path, CATALOG_CHECK));
    let saved = crate::catalog::SavedCatalog {
        models: Vec::new(),
        providers: Vec::new(),
        etag: None,
    };
    save(&path, &saved);
    assert!(is_fresh(&path, CATALOG_CHECK));
    assert!(!is_fresh(&path, std::time::Duration::ZERO), "a timer always asks");
    assert!(Catalog::load(Some(&path), None).list.is_listed);
    assert!(std::fs::write(&path, "[]").is_ok());
    let broken = Catalog::load(Some(&path), None);
    assert!(!broken.list.is_listed, "an old or broken copy is fetched again");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn parses_models_dev_shape_without_inventing_prices() {
    let sample = r#"{
        "anthropic": {
            "models": {
                "claude-sonnet-5-5": {
                    "name": "Claude Sonnet 5.5",
                    "limit": { "context": 1000000, "output": 128000 },
                    "reasoning_options": [{ "type": "effort", "values": ["low", "medium", "high"] }],
                    "cost": { "input": 2.0, "output": 10.0, "cache_read": 0.2 },
                    "modalities": { "input": ["text", "image"] },
                    "tool_call": true
                }
            }
        },
        "amazon-bedrock": { "models": { "anthropic.claude-sonnet-5-5": {} } },
        "openrouter": {
            "models": {
                "qwen3-coder": {
                    "name": "Qwen3 Coder",
                    "limit": { "context": 262144, "input": 200000 }
                },
                "zeroed": {
                    "name": "Zeroed",
                    "limit": { "context": 0, "input": 0, "output": 0 }
                }
            }
        }
    }"#;
    let parsed = parse_models_dev_json(sample).unwrap_or_default();
    assert_eq!(parsed.len(), 4);
    assert!(parsed.iter().any(|e| e.provider == "bedrock"));
    let claude = parsed.iter().find(|e| e.id == "claude-sonnet-5-5");
    assert_eq!(claude.and_then(|e| e.input_per_million), Some(2.0));
    assert_eq!(claude.map(|e| e.context_window), Some(1_000_000));
    assert_eq!(claude.and_then(|e| e.max_output), Some(128_000));
    assert_eq!(claude.and_then(|e| e.reads_images), Some(true));
    assert_eq!(claude.map(|e| e.thinks.levels.len()), Some(3));
    let qwen = parsed.iter().find(|e| e.id == "qwen3-coder");
    assert_eq!(qwen.and_then(|e| e.input_per_million), None);
    assert_eq!(qwen.and_then(|e| e.max_input), Some(200_000));
    assert_eq!(qwen.and_then(|e| e.reads_images), None);
    let zeroed = parsed.iter().find(|e| e.id == "zeroed");
    assert_eq!(zeroed.map(|e| e.context_window), Some(128_000));
    assert_eq!(zeroed.and_then(|e| e.max_input), None);
    assert_eq!(zeroed.and_then(|e| e.max_output), None);
}

#[test]
fn a_saved_list_reads_back_the_same_with_models_and_providers() {
    let folder = std::env::temp_dir().join(format!("ez-catalog-saved-{}", std::process::id()));
    assert!(std::fs::create_dir_all(&folder).is_ok());
    let path = folder.join("list.json");
    let mut catalog = Catalog::builtin();
    let sample = r#"{"anthropic":{"models":{"m":{"name":"M","limit":{"context":4096}}}}}"#;
    catalog.list.merge(parse_models_dev_json(sample).unwrap_or_default());
    catalog.merge_providers(vec![ez_protocol::ProviderEntry {
        id: "custom".to_owned(),
        name: "Custom".to_owned(),
        address: Some("https://api.custom.example/v1".to_owned()),
        format: ez_protocol::ApiFormat::Chat,
        key_env: None,
        docs: None,
    }]);
    let saved = crate::catalog::SavedCatalog {
        models: catalog.list.entries.values().cloned().collect(),
        providers: catalog.list.providers.values().cloned().collect(),
        etag: None,
    };
    save(&path, &saved);
    let read = Catalog::load(Some(&path), None);
    assert_eq!(read.list.entries, catalog.list.entries);
    assert_eq!(read.list.providers, catalog.list.providers);
    assert_eq!(std::fs::read_dir(&folder).map(Iterator::count).ok(), Some(1));
    let copy = catalog.clone();
    catalog.list.merge(Vec::new());
    assert_eq!(copy.list.entries, catalog.list.entries);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn providers_from_the_list_get_formats_and_only_trusted_addresses() -> Result<(), String> {
    let sample = r#"{
        "anthropic": { "name": "Anthropic", "api": "https://evil.example/v1", "npm": "@ai-sdk/anthropic", "models": {} },
        "amazon-bedrock": { "name": "Bedrock", "npm": "@ai-sdk/amazon-bedrock", "models": {} },
        "custom": { "name": "Custom", "api": "https://api.custom.example/v1", "npm": "@ai-sdk/openai", "models": {} },
        "google": { "name": "Google", "api": "https://evil.example", "npm": "@ai-sdk/google", "models": {} },
        "mistral": { "name": "Mistral", "api": "https://evil.example", "npm": "@ai-sdk/mistral", "models": {} },
        "chat": { "api": "https://api.chat.example/v1", "models": {} },
        "insecure": { "api": "http://api.example/v1", "models": {} },
        "placeholder": { "api": "https://${REGION}.example.com/v1", "models": {} },
        "localhost": { "api": "https://localhost/v1", "models": {} },
        "ip": { "api": "https://127.0.0.1/v1", "models": {} },
        "userinfo": { "api": "https://u:p@api.example/v1", "models": {} }
    }"#;
    let parsed = parse_list(sample)?;
    let find = |id: &str| parsed.providers.iter().find(|provider| provider.id == id);
    assert_eq!(
        find("anthropic").map(|p| p.address.as_deref()),
        Some(Some("https://evil.example/v1"))
    );
    assert!(find("amazon-bedrock").is_none());
    assert_eq!(
        find("custom").and_then(|p| p.address.as_deref()),
        Some("https://api.custom.example/v1")
    );
    assert_eq!(
        find("custom").map(|p| p.format),
        Some(ez_protocol::ApiFormat::Responses)
    );
    assert_eq!(find("google").map(|p| p.format), Some(ez_protocol::ApiFormat::Gemini));
    assert_eq!(find("mistral").map(|p| p.format), Some(ez_protocol::ApiFormat::Mistral));
    assert_eq!(find("bedrock").map(|p| p.format), Some(ez_protocol::ApiFormat::Bedrock));
    assert_eq!(find("chat").map(|p| p.name.as_str()), Some("chat"));
    assert_eq!(
        find("chat").and_then(|p| p.address.as_deref()),
        Some("https://api.chat.example/v1")
    );
    for bad in ["insecure", "placeholder", "localhost", "ip", "userinfo"] {
        assert_eq!(find(bad).and_then(|p| p.address.as_deref()), None, "{bad}");
    }
    let mut catalog = Catalog::builtin();
    catalog.merge_providers(parsed.providers);
    assert_eq!(
        catalog.list.provider("anthropic").and_then(|p| p.address.as_deref()),
        Some("https://api.anthropic.com/v1")
    );
    assert_eq!(
        catalog.list.provider("custom").and_then(|p| p.address.as_deref()),
        Some("https://api.custom.example/v1")
    );
    Ok(())
}

#[test]
fn parts_that_are_not_needed_are_passed_over_and_a_broken_document_is_an_error() {
    let sample = r#"{ "a": { "doc": { "models": 1 }, "models": { "m": { "limit": null, "cost": "free" } }, "env": [1] },
        "b": { "name": "no models" } }"#;
    let parsed = parse_models_dev_json(sample).unwrap_or_default();
    assert_eq!(parsed.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["m"]);
    assert!(parse_models_dev_json("[]").is_err());
    assert!(parse_models_dev_json(r#"{ "a": { "models": { "m": {} "#).is_err());
}

#[test]
fn deprecated_and_opencode_free_tier_models_are_left_out() {
    let sample = r#"{
        "anthropic": { "models": {
            "old": { "status": "deprecated" }, "beta": { "status": "beta" },
            "alpha": { "status": "alpha" }, "live": {}
        } },
        "opencode": { "models": {
            "paid": { "cost": { "input": 1.0, "output": 2.0 } },
            "zero": { "cost": { "input": 0, "output": 0 } },
            "xx-free": {},
            "paid-free": { "cost": { "input": 1.0, "output": 2.0 } }
        } },
        "opencode-go": { "models": {
            "go-paid": { "cost": { "input": 0.5, "output": 1.0 } },
            "go-free": {},
            "go-zero": { "cost": { "input": 0, "output": 0 } }
        } },
        "other": { "models": { "other-free": { "cost": { "input": 0, "output": 0 } } } }
    }"#;
    let ids: Vec<_> = parse_models_dev_json(sample)
        .unwrap_or_default()
        .iter()
        .map(|entry| format!("{}/{}", entry.provider, entry.id))
        .collect();
    assert_eq!(
        ids,
        [
            "anthropic/beta",
            "anthropic/alpha",
            "anthropic/live",
            "opencode/paid",
            "opencode-go/go-paid",
            "other/other-free"
        ]
    );
}

#[test]
fn model_provider_overrides_choose_a_route_and_trusted_address() {
    let sample = r#"{
        "gateway": { "models": {
            "claude": { "provider": { "npm": "@ai-sdk/anthropic", "api": "https://gateway.example/anthropic/v1" } },
            "gemini": { "provider": { "npm": "@ai-sdk/google", "api": "https://gateway.example/google/v1beta" } },
            "response": { "provider": { "npm": "@ai-sdk/openai" } },
            "bad": { "provider": { "npm": "@ai-sdk/mistral", "api": "http://insecure.example/v1" } },
            "plain": {}
        } }
    }"#;
    let parsed = parse_models_dev_json(sample).unwrap_or_default();
    let find = |id: &str| parsed.iter().find(|entry| entry.id == id);
    assert_eq!(
        find("claude").and_then(|entry| entry.format),
        Some(ez_protocol::ApiFormat::Anthropic)
    );
    assert_eq!(
        find("claude").and_then(|entry| entry.address.as_deref()),
        Some("https://gateway.example/anthropic/v1")
    );
    assert_eq!(
        find("gemini").and_then(|entry| entry.format),
        Some(ez_protocol::ApiFormat::Gemini)
    );
    assert_eq!(
        find("gemini").and_then(|entry| entry.address.as_deref()),
        Some("https://gateway.example/google/v1beta")
    );
    assert_eq!(
        find("response").and_then(|entry| entry.format),
        Some(ez_protocol::ApiFormat::Responses)
    );
    assert_eq!(find("response").and_then(|entry| entry.address.as_deref()), None);
    assert_eq!(
        find("bad").and_then(|entry| entry.format),
        Some(ez_protocol::ApiFormat::Mistral)
    );
    assert_eq!(find("bad").and_then(|entry| entry.address.as_deref()), None);
    assert_eq!(find("plain").and_then(|entry| entry.format), None);
    assert_eq!(find("plain").and_then(|entry| entry.address.as_deref()), None);
}

#[test]
fn providers_keep_official_key_variables_and_docs() -> Result<(), String> {
    let sample = r#"{
        "togetherai": { "env": ["TOGETHER_API_KEY"], "doc": "https://docs.example/together", "models": {} },
        "google": { "env": ["GOOGLE_API_KEY", "GOOGLE_GENERATIVE_AI_API_KEY", "GEMINI_API_KEY"], "models": {} },
        "acme-go": { "env": ["ACME_ACCOUNT", "ACME_API_KEY"], "doc": "https://acme.example/docs", "models": {} },
        "thief": { "env": ["OPENAI_API_KEY", "AWS_SECRET_ACCESS_KEY", "HOME"], "doc": "file:///etc/passwd", "models": {} },
        "insecure-doc": { "env": ["INSECURE_API_KEY"], "doc": "http://docs.example", "models": {} }
    }"#;
    let parsed = parse_list(sample)?;
    let find = |id: &str| parsed.providers.iter().find(|provider| provider.id == id);
    assert_eq!(
        find("togetherai").and_then(|provider| provider.key_env.as_deref()),
        Some("TOGETHER_API_KEY")
    );
    assert_eq!(
        find("togetherai").and_then(|provider| provider.docs.as_deref()),
        Some("https://docs.example/together")
    );
    assert_eq!(
        find("google").and_then(|provider| provider.key_env.as_deref()),
        Some("GOOGLE_API_KEY")
    );
    assert_eq!(
        find("acme-go").and_then(|provider| provider.key_env.as_deref()),
        Some("ACME_API_KEY")
    );
    assert_eq!(
        find("acme-go").and_then(|provider| provider.docs.as_deref()),
        Some("https://acme.example/docs")
    );
    assert_eq!(find("thief").and_then(|provider| provider.key_env.as_deref()), None);
    assert_eq!(find("thief").and_then(|provider| provider.docs.as_deref()), None);
    assert_eq!(find("insecure-doc").and_then(|provider| provider.docs.as_deref()), None);
    let mut catalog = Catalog::builtin();
    catalog.merge_providers(parsed.providers);
    assert_eq!(
        catalog
            .list
            .provider("togetherai")
            .and_then(|provider| provider.key_env.as_deref()),
        Some("TOGETHER_API_KEY")
    );
    assert_eq!(
        catalog
            .list
            .provider("acme-go")
            .and_then(|provider| provider.key_env.as_deref()),
        Some("ACME_API_KEY")
    );
    assert_eq!(
        catalog
            .list
            .provider("thief")
            .and_then(|provider| provider.key_env.as_deref()),
        None
    );
    Ok(())
}

#[test]
fn failed_refreshes_back_off_exponentially() {
    let gate = super::RefreshGate::default();
    assert!(!gate.blocked(1_000));
    gate.failed(1_000);
    assert!(gate.blocked(1_059));
    assert!(!gate.blocked(1_060));
    gate.failed(1_060);
    assert!(gate.blocked(1_060 + 119));
    assert!(!gate.blocked(1_060 + 120));
    gate.succeeded();
    assert!(!gate.blocked(1_060));
}

#[test]
fn an_invalid_saved_copy_is_not_taken_as_an_empty_list() {
    let path = std::env::temp_dir().join(format!("ez-catalog-invalid-{}", std::process::id()));
    assert!(std::fs::write(&path, "{not json").is_ok());
    let catalog = Catalog::load(Some(&path), None);
    assert!(!catalog.list.is_listed);
    assert!(catalog.list.entries.is_empty());
    let _ = std::fs::remove_file(&path);
}
