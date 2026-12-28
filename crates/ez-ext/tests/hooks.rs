//! Real commands as hooks: good ones, and every way for one to go wrong.
#![cfg(unix)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::{HeardCall, HookRunner, Moment, Scene, Word};
use ez_ext::{HookCommands, HookSet, HookTrust, TrustStatus};
use ez_protocol::{Environment, Guests, Hook, HookGroup, Hooks, ModelId, PermissionMode};
use serde_json::{Value, json};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

type Tested = Result<(), Box<dyn std::error::Error>>;

struct TempFolder(PathBuf);

impl TempFolder {
    fn new() -> std::io::Result<Self> {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("ez-hooks-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn group(matcher: &str, commands: &[&str]) -> Vec<HookGroup> {
    let hook = |command: &&str| Hook {
        command: (*command).to_owned(),
        timeout: Some(2),
        ..Hook::default()
    };
    vec![HookGroup {
        matcher: matcher.to_owned(),
        hooks: commands.iter().map(hook).collect(),
    }]
}

fn before(matcher: &str, commands: &[&str]) -> Hooks {
    Hooks {
        pre_tool_use: group(matcher, commands),
        ..Hooks::default()
    }
}

/// The hooks at work in a folder of their own, and what they told the user.
struct Bench {
    folder: TempFolder,
    hooks: HookCommands,
    told: Arc<Mutex<Vec<String>>>,
}

impl Bench {
    fn new(hooks: Hooks) -> std::io::Result<Self> {
        let folder = TempFolder::new()?;
        let told = Arc::new(Mutex::new(Vec::new()));
        let lines = Arc::clone(&told);
        let set = HookSet {
            hooks,
            folder: folder.0.clone(),
        };
        let hooks = HookCommands {
            sets: vec![set],
            guests: Guests {
                size: Some(4096),
                ..Guests::default()
            },
            env: Environment::current(),
            overflow: folder.0.join("large"),
            tell: Box::new(move |line| lines.lock().unwrap_or_else(PoisonError::into_inner).push(line)),
            rounds: AtomicU32::new(0),
        };
        Ok(Self { folder, hooks, told })
    }

    async fn at(&self, moment: Moment<'_>) -> Word {
        let model = ModelId {
            provider: "lab".to_owned(),
            id: "fast-1".to_owned(),
        };
        let scene = Scene {
            session_id: "s-1",
            cwd: &self.folder.0,
            model: &model,
            mode: PermissionMode::Build,
        };
        self.hooks.run(scene, moment).await
    }

    async fn before(&self, name: &str, input: &Value) -> Word {
        self.at(Moment::BeforeTool(HeardCall { id: "c-1", name, input })).await
    }

    fn told(&self) -> Vec<String> {
        self.told.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

#[tokio::test]
async fn a_hook_reads_the_event_in_the_shared_format() -> Tested {
    let bench = Bench::new(before("Edit|Write", &["cat > \"$CLAUDE_PROJECT_DIR/heard.json\""]))?;
    let word = bench.before("edit", &json!({ "path": "src/a.rs" })).await;
    assert_eq!(word, Word::default());
    let heard: Value = serde_json::from_slice(&std::fs::read(bench.folder.0.join("heard.json"))?)?;
    let expected = json!({
        "session_id": "s-1",
        "cwd": bench.folder.0,
        "model": "fast-1",
        "permission_mode": "acceptEdits",
        "hook_event_name": "PreToolUse",
        "tool_name": "Edit",
        "tool_use_id": "c-1",
        "tool_input": { "path": "src/a.rs", "file_path": bench.folder.0.join("src/a.rs") },
    });
    assert_eq!(heard, expected);
    std::fs::remove_file(bench.folder.0.join("heard.json"))?;
    bench.before("read", &json!({ "path": "src/a.rs" })).await;
    assert!(!bench.folder.0.join("heard.json").exists(), "it is not for reading");
    Ok(())
}

#[tokio::test]
async fn hooks_run_side_by_side_and_speak_in_their_order() -> Tested {
    // Each waits for the other, and the first one ends last.
    let first = "touch one; until [ -e two ]; do :; done; echo first >&2; exit 2";
    let second = "until [ -e one ]; do :; done; echo second >&2; touch two; exit 2";
    let bench = Bench::new(before("", &[first, second]))?;
    let word = bench.before("shell", &json!({ "command": "ls" })).await;
    assert_eq!(word.stop.as_deref(), Some("first\nsecond"));
    Ok(())
}

#[tokio::test]
async fn a_broken_hook_keeps_the_tool_from_running() -> Tested {
    let flood = "head -c 100000 /dev/zero | tr '\\0' x";
    for (command, why) in [
        ("exit 3", "failed with exit code 3"),
        ("sleep 30", "took longer than 2 seconds and was ended"),
        (flood, "answered with more than 4096 bytes"),
        ("kill -9 $$", "was ended by a signal"),
        ("echo '{ no'", "answered with broken JSON"),
    ] {
        let bench = Bench::new(before("*", &[command]))?;
        let word = bench.before("shell", &json!({ "command": "ls" })).await;
        let stop = word.stop.unwrap_or_default();
        assert!(
            stop.contains(why) && stop.ends_with("so the tool did not run"),
            "{stop}"
        );
        let left = std::fs::read_dir(bench.folder.0.join("large")).map_or(0, Iterator::count);
        assert_eq!(left, 0, "a large answer is not kept");
    }
    Ok(())
}

#[tokio::test]
async fn a_broken_hook_after_a_tool_costs_one_line() -> Tested {
    let hooks = Hooks {
        post_tool_use: group("", &["exit 1"]),
        ..Hooks::default()
    };
    let bench = Bench::new(hooks)?;
    let input = json!({ "command": "ls" });
    let call = HeardCall {
        id: "c-1",
        name: "shell",
        input: &input,
    };
    let word = bench.at(Moment::AfterTool(call, &json!("a.txt"))).await;
    assert_eq!(word, Word::default());
    assert_eq!(bench.told(), ["the hook `exit 1` failed with exit code 1"]);
    Ok(())
}

#[tokio::test]
async fn a_turn_in_which_nothing_happens_is_not_kept_going_for_ever() -> Tested {
    let hooks = Hooks {
        stop: group("", &["echo again >&2; exit 2"]),
        ..Hooks::default()
    };
    let bench = Bench::new(hooks)?;
    let mut rounds = 0;
    while bench
        .at(Moment::Stop {
            again: rounds > 0,
            said: "",
        })
        .await
        .stop
        .is_some()
    {
        rounds += 1;
    }
    assert_eq!((rounds, bench.told().len()), (8, 1));
    Ok(())
}

#[tokio::test]
async fn a_session_starts_with_what_a_hook_prints() -> Tested {
    let hooks = Hooks {
        session_start: group("startup", &["echo The build is red."]),
        ..Hooks::default()
    };
    let bench = Bench::new(hooks)?;
    let word = bench.at(Moment::SessionStart { again: false }).await;
    assert_eq!(word.add, ["The build is red."]);
    assert_eq!(bench.at(Moment::SessionStart { again: true }).await, Word::default());
    Ok(())
}

#[test]
fn a_yes_counts_until_the_hooks_change() -> Tested {
    let folder = TempFolder::new()?;
    let trust = HookTrust::new(folder.0.join("state").join("allowed.json"));
    let mut set = HookSet {
        hooks: before("Bash", &["./check.sh"]),
        folder: folder.0.clone(),
    };
    assert_eq!(trust.check(&set)?, TrustStatus::New);
    trust.agree(&set)?;
    assert_eq!(trust.check(&set)?, TrustStatus::Agreed);
    set.hooks = before("Bash", &["./other.sh"]);
    assert!(matches!(trust.check(&set)?, TrustStatus::Changed { .. }));
    assert!(trust.forget(&folder.0)?);
    assert_eq!(trust.check(&set)?, TrustStatus::New);
    assert!(!trust.forget(&folder.0)?);
    Ok(())
}
