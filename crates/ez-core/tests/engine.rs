//! Integration tests for `ez-core`: config, permissions, checkpoints, logs, compaction, turn loop.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ez_core::agents_md::{combine_agents_md, load_agents_md};
use ez_core::bus::EventBus;
use ez_core::compact::{compact_messages, estimate_tokens};
use ez_core::config::{Config, LayoutMode, Look, PermissionMode, PermissionRules};
use ez_core::jsonc::strip_jsonc;
use ez_core::permissions::{CallCheck, Decision, check_permission};
use ez_core::secrets::{MemoryStore, SecretStore};
use ez_core::session_log::SessionStore;
use ez_core::{AllowTrustedGate, Question, Session, SessionSetup, ToolExecutor, TurnEnd};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Message, ToolSpec};
use ez_protocol::{ModelId, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("ez-core-{tag}-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    let _ = std::fs::create_dir_all(&path);
    path
}

struct StubTools;

impl ToolExecutor for StubTools {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "write".to_owned(),
            description: "write file".to_owned(),
            input_schema: json!({ "type": "object" }),
        }]
    }

    async fn execute(&self, name: &str, input: Value, cwd: PathBuf, _cancel: CancellationToken) -> ToolResult {
        if name == "write"
            && let (Some(rel), Some(content)) = (
                input.get("path").and_then(Value::as_str),
                input.get("content").and_then(Value::as_str),
            )
        {
            let target = cwd.join(rel);
            let _ = std::fs::write(&target, content);
            return ToolResult::Ok {
                output: json!(format!("wrote {rel}")),
            };
        }
        ToolResult::Error {
            message: format!("unknown tool {name}"),
        }
    }
}

#[test]
fn config_merges_jsonc_user_and_project_files_and_emits_schema() {
    let root = temp_dir("config");
    let user_cfg = root.join("user.jsonc");
    let proj_dir = root.join("proj");
    let _ = std::fs::create_dir_all(proj_dir.join(".ezcode"));
    let _ = std::fs::write(
        &user_cfg,
        "{\n  // user theme\n  \"look\": \"paper\",\n  \"layout\": \"wide\",\n}\n",
    );
    let _ = std::fs::write(
        proj_dir.join(".ezcode/config.jsonc"),
        "{\n  /* project override */\n  \"look\": \"term16\",\n  \"permissions\": { \"mode\": \"ask\", },\n}\n",
    );
    let cfg = Config::load(Some(&user_cfg), &proj_dir).map(|loaded| loaded.config);
    assert!(cfg.is_ok(), "{cfg:?}");
    if let Ok(cfg) = cfg {
        assert_eq!(cfg.look, Look::Term16);
        assert_eq!(cfg.layout, LayoutMode::Wide);
        assert_eq!(cfg.permissions.mode, PermissionMode::Ask);
    }
    assert!(strip_jsonc("{\"a\": \"http://x\", // c\n}").contains("http://x"));
    let schema = Config::json_schema();
    assert!(schema.get("properties").is_some());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn permissions_enforce_ask_build_deny_allow_and_untrusted_always_ask() {
    let build = PermissionRules {
        mode: PermissionMode::Build,
        allow: vec!["cargo test*".to_owned()],
        deny: vec!["rm -rf *".to_owned()],
    };
    assert_eq!(
        check_permission(
            &build,
            CallCheck {
                name: "edit",
                input: &json!({ "path": "src/lib.rs" }),
                cwd: Path::new("/work"),
                untrusted: false,
            }
        ),
        Decision::Allow
    );
    assert_eq!(
        check_permission(
            &build,
            CallCheck {
                name: "shell",
                input: &json!({ "command": "cargo test --workspace" }),
                cwd: Path::new("/work"),
                untrusted: false,
            }
        ),
        Decision::Allow
    );
    assert!(matches!(
        check_permission(
            &build,
            CallCheck {
                name: "shell",
                input: &json!({ "command": "rm -rf /" }),
                cwd: Path::new("/work"),
                untrusted: false,
            }
        ),
        Decision::Deny { .. }
    ));
    assert!(matches!(
        check_permission(
            &build,
            CallCheck {
                name: "edit",
                input: &json!({ "path": "src/lib.rs" }),
                cwd: Path::new("/work"),
                untrusted: true,
            }
        ),
        Decision::Ask(Question { untrusted: true, .. })
    ));
    let ask = PermissionRules {
        mode: PermissionMode::Ask,
        ..PermissionRules::default()
    };
    assert!(matches!(
        check_permission(
            &ask,
            CallCheck {
                name: "write",
                input: &json!({ "path": "a.txt" }),
                cwd: Path::new("/work"),
                untrusted: false,
            }
        ),
        Decision::Ask(Question { untrusted: false, .. })
    ));
}

#[test]
fn agents_md_loads_user_then_root_to_cwd() {
    let root = temp_dir("agents");
    let user = root.join("global-AGENTS.md");
    let repo = root.join("repo");
    let sub = repo.join("crates/app");
    let _ = std::fs::create_dir_all(repo.join(".git"));
    let _ = std::fs::create_dir_all(&sub);
    let _ = std::fs::write(&user, "global rule");
    let _ = std::fs::write(repo.join("AGENTS.md"), "repo rule");
    let _ = std::fs::write(sub.join("AGENTS.md"), "app rule");
    let combined = combine_agents_md(&load_agents_md(Some(&user), &sub));
    let gi = combined.find("global rule").unwrap_or(usize::MAX);
    let ri = combined.find("repo rule").unwrap_or(usize::MAX);
    let ai = combined.find("app rule").unwrap_or(usize::MAX);
    assert!(gi < ri && ri < ai, "{combined}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn memory_secret_store_round_trips_and_deletes() {
    let store = MemoryStore::default();
    assert_eq!(store.get("anthropic").ok().flatten(), None);
    assert!(store.set("anthropic", "test-secret").is_ok());
    assert_eq!(store.get("anthropic").ok().flatten().as_deref(), Some("test-secret"));
    assert!(store.delete("anthropic").is_ok());
    assert_eq!(store.get("anthropic").ok().flatten(), None);
}

#[test]
fn compact_preserves_system_and_recent_turns_with_summary() {
    let messages = vec![
        Message::System {
            text: "system".to_owned(),
        },
        Message::User {
            text: "first long prompt ".repeat(20),
        },
        Message::Model {
            text: "first reply ".repeat(20),
            calls: Vec::new(),
        },
        Message::User {
            text: "recent prompt".to_owned(),
        },
    ];
    let before = estimate_tokens(&messages);
    let compacted = compact_messages(&messages, 1);
    assert!(compacted.is_some());
    if let Some(c) = compacted {
        assert!(c.summary.contains("Summary of 2 earlier messages"));
        assert!(c.saved_tokens > 0 && estimate_tokens(&c.messages) < before);
        assert_eq!(c.messages.len(), 3);
    }
}

#[tokio::test]
async fn turn_loop_runs_tool_logs_jsonl_indexes_sqlite_and_rewinds() {
    let root = temp_dir("turn");
    let proj = root.join("proj");
    let logs = root.join("logs");
    let _ = std::fs::create_dir_all(&proj);
    let target = proj.join("hello.txt");
    let _ = std::fs::write(&target, "before");

    let store = SessionStore::open(&logs);
    assert!(store.is_ok(), "{store:?}");
    let Ok(store) = store else {
        return;
    };
    let bus = EventBus::default();
    let mut rx = bus.subscribe();
    let mut session = Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: proj.clone(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules::default(),
        system_prompt: "Be concise.".to_owned(),
        bus,
        log: Some(store.clone()),
    });
    let provider = FakeProvider::new(vec![
        FakeTurn::Tool {
            name: "write".to_owned(),
            input: json!({ "path": "hello.txt", "content": "after" }),
        },
        FakeTurn::Text(vec!["updated hello.txt".to_owned()]),
    ]);
    let reply = session
        .run_turn(
            "update hello",
            &provider,
            &StubTools,
            &AllowTrustedGate,
            CancellationToken::new(),
        )
        .await;
    assert_eq!(reply, TurnEnd::Done("updated hello.txt".to_owned()));
    assert_eq!(std::fs::read_to_string(&target).ok().as_deref(), Some("after"));
    assert!(rx.try_recv().is_ok());

    let loaded = store.load("s-1");
    assert!(loaded.is_ok_and(|events| events.len() >= 5));
    let _ = store.rebuild_index();
    assert_eq!(store.search("update hello").len(), 1);
    assert!(store.fork("s-1", "s-2").is_ok());
    assert_eq!(store.list().len(), 2);
    assert!(store.delete("s-2").is_ok());
    assert_eq!(store.list().len(), 1);

    let preview = session.checkpoints.preview(0);
    assert_eq!(preview.clean_files, vec![target.clone()]);
    let outcome = session.checkpoints.rewind(0, false);
    assert_eq!(outcome.restored, vec![target.clone()]);
    assert_eq!(std::fs::read_to_string(&target).ok().as_deref(), Some("before"));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn element_styles_config_defaults_partial_unknown_and_schema() {
    let defaults = Config::default().styles;
    assert_eq!(defaults.tabs, ez_core::TabsStyle::Underline);
    assert_eq!(defaults.bar, ez_core::BarStyle::Chips);
    assert_eq!(defaults.tokens, ez_core::TokensStyle::Bar);
    assert_eq!(defaults.tools, ez_core::ToolsStyle::Tree);
    assert_eq!(defaults.thinking, ez_core::ThinkingStyle::Fading);

    let root = temp_dir("styles-config");
    let user_cfg = root.join("user.jsonc");
    let proj_dir = root.join("proj");
    let _ = std::fs::create_dir_all(proj_dir.join(".ezcode"));
    let _ = std::fs::write(
        &user_cfg,
        "{\n  \"look\": \"paper\",\n  \"styles\": { \"bar\": \"labels\" },\n}\n",
    );
    let _ = std::fs::write(
        proj_dir.join(".ezcode/config.jsonc"),
        "{\n  \"styles\": { \"tabs\": \"boxes\" },\n}\n",
    );
    let cfg = Config::load(Some(&user_cfg), &proj_dir).map(|loaded| loaded.config);
    assert!(cfg.is_ok(), "{cfg:?}");
    if let Ok(cfg) = cfg {
        assert_eq!(cfg.look, Look::Paper);
        assert_eq!(cfg.styles.tabs, ez_core::TabsStyle::Boxes);
        assert_eq!(cfg.styles.bar, ez_core::BarStyle::Labels);
        assert_eq!(cfg.styles.tokens, ez_core::TokensStyle::Bar);
        assert_eq!(cfg.styles.tools, ez_core::ToolsStyle::Tree);
        assert_eq!(cfg.styles.thinking, ez_core::ThinkingStyle::Fading);
        let saved = serde_json::to_value(&cfg);
        assert!(saved.is_ok(), "styles config serializes");
        if let Ok(saved) = saved {
            let back = serde_json::from_value::<Config>(saved);
            assert!(back.is_ok(), "styles config round trips");
            if let Ok(back) = back {
                assert_eq!(back, cfg);
            }
        }
    }

    let bad = root.join("bad.jsonc");
    let empty_proj = root.join("empty-proj");
    let _ = std::fs::create_dir_all(&empty_proj);
    let _ = std::fs::write(&bad, "{\"styles\": {\"tabs\": \"sparkle\"}}");
    let err = Config::load(Some(&bad), &empty_proj);
    assert!(matches!(err, Err(ez_core::ConfigError::Parse { .. })), "{err:?}");

    let schema = Config::json_schema();
    assert_eq!(schema["properties"]["styles"]["$ref"], "#/$defs/StyleChoices");
    let defs = &schema["$defs"];
    let styles = &defs["StyleChoices"]["properties"];
    for (element, def_name, values) in [
        (
            "tabs",
            "TabsStyle",
            ["folder", "blocks", "underline", "numbers", "boxes"].as_slice(),
        ),
        (
            "bar",
            "BarStyle",
            ["chips", "mode", "words", "labels", "prompt"].as_slice(),
        ),
        (
            "tokens",
            "TokensStyle",
            ["line", "chips", "bar", "trace", "ledger"].as_slice(),
        ),
        (
            "tools",
            "ToolsStyle",
            ["framed", "tree", "cards", "columns", "badges"].as_slice(),
        ),
        (
            "thinking",
            "ThinkingStyle",
            ["full", "ticker", "framed", "fading"].as_slice(),
        ),
    ] {
        assert_eq!(styles[element]["$ref"], format!("#/$defs/{def_name}"));
        let list = defs[def_name]["oneOf"].as_array();
        assert!(list.is_some(), "{def_name} has no oneOf values");
        if let Some(list) = list {
            let names: Vec<&str> = list.iter().filter_map(|v| v["const"].as_str()).collect();
            assert_eq!(names, values, "{element}");
        }
    }
    let _ = std::fs::remove_dir_all(root);
}
