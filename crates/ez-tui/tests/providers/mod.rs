//! A computer with two providers and a local server that are ready, and what is said about each.

#![allow(dead_code)] // Each test file takes what it needs.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent};
use ez_protocol::{ApiFormat, KeyCheck, ModelEntry, ModelId, ModelList, ProviderEntry, UiAction};
use ez_tui::input::handle_key;
use ez_tui::store::{AppState, Screen};

/// Newest first: the name, what it holds, and what a million tokens cost in and out.
const MODELS: [(&str, u64, f64, f64); 14] = [
    ("DeepSeek V4.1 Flash", 1_000_000, 0.15, 0.6),
    ("DeepSeek V4.1 Flash Fast", 1_000_000, 0.3, 1.2),
    ("MiniMax M4", 1_000_000, 0.8, 3.1),
    ("Kimi K3.1 Pro", 1_048_576, 2.0, 10.0),
    ("GLM-5.4", 1_000_000, 1.4, 4.4),
    ("Grok 4.7", 500_000, 2.0, 6.0),
    ("Gemini 4 Argon", 1_000_000, 4.0, 20.0),
    ("GPT-6 Luna", 1_000_000, 0.1, 0.5),
    ("Claude Haiku 5.5", 1_000_000, 0.1, 0.5),
    ("Hy4", 1_000_000, 0.83, 2.5),
    ("Qwen4 Max", 1_000_000, 1.5, 4.5),
    ("Beam Free", 1_000_000, 0.0, 0.0),
    ("MiMo-V2.6-Pro", 1_000_000, 0.44, 0.87),
    ("SubQ Savant 1.5", 4_000_000, 0.1, 0.5),
];

pub fn entry(provider: &str, id: &str) -> ModelEntry {
    ModelEntry {
        provider: provider.to_owned(),
        id: id.to_owned(),
        label: id.to_owned(),
        address: None,
        format: None,
        context_window: 1_000,
        input_per_million: Some(0.0),
        output_per_million: Some(0.0),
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

/// What a check of the setup says about a provider that is ready.
pub fn ready(provider: &str, detail: &str) -> (String, String, &'static str, String) {
    ("models".to_owned(), provider.to_owned(), "pass", detail.to_owned())
}

pub fn provider(id: &str, name: &str) -> ProviderEntry {
    ProviderEntry {
        id: id.to_owned(),
        name: name.to_owned(),
        address: Some(format!("https://{id}.example/v1")),
        format: ApiFormat::Chat,
        key_env: None,
        docs: Some(format!("https://docs.{id}.example/keys")),
    }
}

/// Nothing picked and nothing connected.
pub fn fresh(screen: Screen) -> AppState {
    let none = ModelId {
        provider: String::new(),
        id: String::new(),
    };
    let mut state = AppState::new(screen, "~/checkout", none);
    state.view.id = "s-1".to_owned();
    state
}

/// Adds a provider. One the list has keeps what is known about it and only gets its page.
pub fn add_provider(list: &mut ModelList, entry: ProviderEntry) {
    let providers = Arc::make_mut(&mut list.providers);
    match providers.get_mut(&entry.id) {
        Some(known) => known.docs = entry.docs,
        None => drop(providers.insert(entry.id.clone(), entry)),
    }
}

/// OpenCode Go with its key in the environment, OpenDesign with a saved one, and Ollama running.
pub fn connected(screen: Screen) -> AppState {
    let mut state = fresh(screen);
    add_provider(&mut state.catalog, provider("opencode-go", "OpenCode Go"));
    add_provider(&mut state.catalog, provider("opendesign", "OpenDesign Cloud"));
    let listed = MODELS
        .iter()
        .zip(0..)
        .map(|((name, holds, input, output), age)| ModelEntry {
            label: (*name).to_owned(),
            context_window: *holds,
            input_per_million: Some(*input),
            output_per_million: Some(*output),
            released: Some(format!("2026-{:02}-01", 12 - age / 2)),
            ..entry("opencode-go", &name.to_lowercase().replace(' ', "-"))
        });
    state.catalog.merge(listed.collect());
    for id in ["deepseek-v4.1-flash", "deepseek-v4.1-flash-eco", "deepseek-v4-flash"] {
        state.catalog.merge(vec![entry("opendesign", id)]);
    }
    let local = ["gemma4", "qwen4", "gpt-oss", "glm-5"].map(|id| ModelEntry {
        local: true,
        ..entry("ollama", id)
    });
    state.catalog.merge(local.to_vec());
    state.doctor_rows = vec![
        ready("opencode-go", "key found in OPENCODE_API_KEY"),
        ready("opendesign", "configured"),
        ready("ollama", "answering"),
    ];
    state
}

pub fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

pub fn write(state: &mut AppState, text: &str) {
    text.chars().for_each(|ch| press(state, KeyCode::Char(ch)));
}

/// The provider says that the key it was asked about last works.
pub fn takes_the_key(state: &mut AppState) {
    let number = state.pending_actions.iter().rev().find_map(|action| match action {
        UiAction::CheckKey { number, .. } => Some(*number),
        _ => None,
    });
    assert!(number.is_some(), "the key is asked about before it is saved");
    state.key_checked(number.unwrap_or_default(), KeyCheck::Works);
}

/// Opens the form of a provider in the model list.
pub fn open_form(state: &mut AppState, provider: &str) {
    state.open_models();
    write(state, provider);
    press(state, KeyCode::Enter);
    assert!(state.connect.is_some(), "{provider} takes a key");
}
