//! What each provider is told about thinking, from the user's level and what the catalog knows.

use ez_models::anthropic::anthropic_body;
use ez_models::bedrock::bedrock_body;
use ez_models::catalog_refresh::parse_models_dev_json;
use ez_models::gemini::gemini_body;
use ez_models::openai_responses::responses_body;
use ez_models::{Catalog, Message, Request};
use ez_protocol::{Effort, ModelId};
use serde_json::{Value, json};

/// A few models, listed the way models.dev lists them.
fn catalog() -> Catalog {
    let levels = |values: &[&str]| json!({ "type": "effort", "values": values });
    let model = |options: Value| json!({ "reasoning_options": options, "limit": { "output": 64000 } });
    let listed = json!({
        "anthropic": { "models": {
            "claude-new": model(json!([levels(&["low", "medium", "high", "xhigh", "max"])])),
            "claude-old": model(json!([{ "type": "toggle" }, { "type": "budget_tokens" }])),
        } },
        "google": { "models": {
            "gemini-3": model(json!([levels(&["low", "medium", "high"])])),
            "gemini-2": model(json!([{ "type": "toggle" }, { "type": "budget_tokens" }])),
        } },
        "openai": { "models": {
            "gpt-new": model(json!([levels(&["none", "low", "medium", "high"])])),
            "gpt-plain": {},
        } },
        "deepseek": { "models": {
            "deepseek-v4": model(json!([levels(&["low", "high"])])),
            "deepseek-v4.1-flash": model(json!([levels(&["low", "high", "max"])])),
        } },
    });
    let mut catalog = Catalog::default();
    catalog
        .list
        .merge(parse_models_dev_json(&listed.to_string()).unwrap_or_default());
    catalog
}

fn request(provider: &str, id: &str, effort: Effort) -> Request {
    let model = ModelId {
        provider: provider.to_owned(),
        id: id.to_owned(),
    };
    Request {
        session_id: "s".to_owned(),
        message_id: "m".to_owned(),
        messages: vec![Message::User { text: "hi".to_owned() }],
        tools: Vec::new(),
        effort,
        limits: catalog().limits(&model),
        model,
    }
}

#[test]
fn claude_thinks_at_the_level_and_shows_it() {
    let body = anthropic_body(&request("anthropic", "claude-new", Effort::default()));
    assert_eq!(body["thinking"], json!({ "type": "adaptive", "display": "summarized" }));
    assert_eq!(body["output_config"], json!({ "effort": "medium" }));
    assert_eq!(body["max_tokens"], 64_000);
    let old = anthropic_body(&request("anthropic", "claude-old", Effort::High));
    assert_eq!(old["thinking"], json!({ "type": "enabled", "budget_tokens": 16_000 }));
    assert!(old.get("output_config").is_none());
    let off = anthropic_body(&request("anthropic", "claude-old", Effort::Off));
    assert_eq!(off["thinking"], json!({ "type": "disabled" }));
    // This one cannot stop, so it thinks as little as it can.
    let least = anthropic_body(&request("anthropic", "claude-new", Effort::Off));
    assert_eq!(least["output_config"], json!({ "effort": "low" }));
}

#[test]
fn bedrock_asks_claude_the_same_way() {
    let body = bedrock_body(&request("bedrock", "eu.anthropic.claude-new", Effort::Medium));
    assert!(
        body.get("additionalModelRequestFields").is_none(),
        "an unknown name says nothing"
    );
    let mut known = request("bedrock", "claude-new", Effort::Medium);
    known.model.id = "claude-new".to_owned();
    let fields = &bedrock_body(&known)["additionalModelRequestFields"];
    assert_eq!(fields["thinking"]["type"], "adaptive");
    assert_eq!(fields["output_config"]["effort"], "medium");
}

#[test]
fn gemini_gets_a_level_or_a_number() {
    let config =
        |id: &str, effort| gemini_body(&request("google", id, effort))["generationConfig"]["thinkingConfig"].clone();
    assert_eq!(
        config("gemini-3", Effort::Medium),
        json!({ "thinkingLevel": "MEDIUM", "includeThoughts": true })
    );
    assert_eq!(
        config("gemini-2", Effort::Medium),
        json!({ "thinkingBudget": 8_000, "includeThoughts": true })
    );
    assert_eq!(config("gemini-2", Effort::Off), json!({ "thinkingBudget": 0 }));
}

#[test]
fn openai_gets_an_effort_and_a_plain_model_nothing() {
    let body = responses_body(&request("openai", "gpt-new", Effort::Medium));
    assert_eq!(body["reasoning"], json!({ "effort": "medium", "summary": "auto" }));
    let off = responses_body(&request("openai", "gpt-new", Effort::Off));
    assert_eq!(off["reasoning"]["effort"], "none");
    let plain = responses_body(&request("openai", "gpt-plain", Effort::Medium));
    assert!(plain.get("reasoning").is_none() && plain.get("include").is_none());
}

#[test]
fn a_model_served_elsewhere_is_known_by_its_name() {
    let known = |id: &str| {
        let model = ModelId {
            provider: "my-server".to_owned(),
            id: id.to_owned(),
        };
        catalog().limits(&model).thinks.levels.len()
    };
    assert_eq!(known("deepseek-v4.1-flash-1214"), 3);
    assert_eq!(known("vendor/DeepSeek-V4.1-Flash"), 3);
    assert_eq!(known("deepseek-v4"), 2);
    assert_eq!(known("deepseek-v40"), 0);
    assert_eq!(known("nobody-knows"), 0);
}

#[test]
fn the_later_of_two_models_with_one_name_stays() {
    let model = |id: &str, window: u32| {
        json!({"provider": "lab", "id": id, "label": id, "context_window": window, "local": false,
            "supports_tools": true})
    };
    let mut catalog = Catalog::builtin();
    let windows = |catalog: &Catalog| {
        let models = catalog.list.models_of("lab");
        models
            .map(|entry| (entry.id.clone(), entry.context_window))
            .collect::<Vec<_>>()
    };

    catalog.merge_json(&json!([model("b", 1), model("a", 2), model("b", 3)]).to_string());
    assert_eq!(windows(&catalog), [("a".to_owned(), 2), ("b".to_owned(), 3)]);

    catalog.merge_json(&json!([model("c", 4), model("a", 5)]).to_string());
    assert_eq!(
        windows(&catalog),
        [("a".to_owned(), 5), ("b".to_owned(), 3), ("c".to_owned(), 4)]
    );
}
