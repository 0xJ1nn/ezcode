//! Integration tests against real stdio child processes behaving as good and broken MCP servers.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use ez_core::MemoryStore;
use ez_ext::{ConnectionLimits, Ground, ServerEntry, ServerStatus, Servers, SignIns, Source, Trust, TrustStatus};
use ez_protocol::{Environment, McpServer, ToolResult};
use serde_json::{Value, json};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TempFolder(PathBuf);

impl TempFolder {
    fn new(label: &str) -> Result<Self, std::io::Error> {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("ez-ext-{label}-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const GUEST: &str = env!("CARGO_BIN_EXE_ez-test-guest");

fn entry(name: &str, mode: &str, source: Source, guest: &str) -> ServerEntry {
    ServerEntry {
        name: name.to_owned(),
        source,
        config: McpServer {
            command: Some(guest.to_owned()),
            args: vec![mode.to_owned()],
            ..McpServer::default()
        },
    }
}

fn fast_limits() -> ConnectionLimits {
    ConnectionLimits {
        start: Some(Duration::from_secs(5)),
        silence: Some(Duration::from_millis(300)),
        tries: Some(2),
        size: Some(4 * 1024),
        backoff: vec![Duration::from_millis(20), Duration::from_millis(40)],
    }
}

fn ground(folder: &TempFolder, limits: ConnectionLimits) -> Result<Ground, Box<dyn std::error::Error>> {
    Ok(Ground {
        trust: Trust::open(folder.0.join("trust.json"))?,
        sign_ins: SignIns::new(folder.0.clone(), std::sync::Arc::new(MemoryStore::default())),
        limits,
        env: Environment::current(),
        folder: folder.0.clone(),
        logs: folder.0.join("logs"),
    })
}

fn open_servers(
    folder: &TempFolder,
    entries: Vec<ServerEntry>,
    limits: ConnectionLimits,
) -> Result<Servers, Box<dyn std::error::Error>> {
    Ok(Servers::open(entries, &ground(folder, limits)?))
}

async fn assert_good_works(servers: &Servers) -> Result<(), Box<dyn std::error::Error>> {
    let tools = servers.tools();
    let result = tools
        .run("good__work", json!({ "input": "ping" }), CancellationToken::new())
        .await
        .ok_or("missing good__work tool")?;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: Value::String("ok:ping".to_owned())
        }
    );
    Ok(())
}

#[tokio::test]
async fn good_server_connects_and_runs_tool() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("good")?;
    let servers = open_servers(&folder, vec![entry("good", "good", Source::User, GUEST)], fast_limits())?;
    servers.ready().await;
    let shown = servers
        .tools()
        .run("good__work", json!({ "input": "picture" }), CancellationToken::new())
        .await;
    let Some(ToolResult::Pictures { text, images }) = shown else {
        return Err(format!("no picture: {shown:?}").into());
    };
    assert_eq!(text, "Here it is.\n[image: image/png]");
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].data, "iVBORw0KGgo=");
    assert_good_works(&servers).await
}

#[tokio::test]
async fn crash_during_call_fails_cleanly_while_good_keeps_working() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("crash")?;
    let servers = open_servers(
        &folder,
        vec![
            entry("good", "good", Source::User, GUEST),
            entry("crash", "crash", Source::User, GUEST),
        ],
        fast_limits(),
    )?;
    servers.ready().await;
    let tools = servers.tools();
    let result = tools
        .run("crash__work", json!({}), CancellationToken::new())
        .await
        .ok_or("missing crash__work tool")?;
    assert!(matches!(result, ToolResult::Error { message } if message.contains("crash")));
    assert_good_works(&servers).await
}

#[tokio::test]
async fn hang_times_out_and_mentions_guests_time() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("hang")?;
    let servers = open_servers(
        &folder,
        vec![
            entry("good", "good", Source::User, GUEST),
            entry("hang", "hang", Source::User, GUEST),
        ],
        fast_limits(),
    )?;
    servers.ready().await;
    let tools = servers.tools();
    let result = tools
        .run("hang__work", json!({}), CancellationToken::new())
        .await
        .ok_or("missing hang__work tool")?;
    assert!(
        matches!(
            result,
            ToolResult::Error { ref message }
                if message.contains("hang") && message.contains("0.3s") && message.contains("guests.time")
        ),
        "unexpected result: {result:?}"
    );
    assert_good_works(&servers).await
}

#[tokio::test]
async fn flood_spills_to_disk_and_returns_valid_prefix() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("flood")?;
    let servers = open_servers(
        &folder,
        vec![
            entry("good", "good", Source::User, GUEST),
            entry("flood", "flood", Source::User, GUEST),
        ],
        ConnectionLimits {
            silence: Some(Duration::from_secs(30)),
            ..fast_limits()
        },
    )?;
    servers.ready().await;
    let tools = servers.tools();
    let result = tools
        .run("flood__work", json!({}), CancellationToken::new())
        .await
        .ok_or("missing flood__work tool")?;
    let ToolResult::Ok {
        output: Value::String(text),
    } = result
    else {
        return Err(format!("expected ToolResult::Ok string, got {result:?}").into());
    };
    assert!(text.starts_with("aaaa"));
    let marker = "full answer saved to ";
    let start = text.find(marker).ok_or("missing overflow path in output")? + marker.len();
    let end = text[start..].find(']').ok_or("unclosed overflow note")? + start;
    let overflow_path = &text[start..end];
    let metadata = std::fs::metadata(overflow_path)?;
    assert!(metadata.len() >= 50 * 1024 * 1024);
    assert_good_works(&servers).await
}

#[tokio::test]
async fn half_message_times_out_cleanly() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("half")?;
    let servers = open_servers(
        &folder,
        vec![
            entry("good", "good", Source::User, GUEST),
            entry("half", "half", Source::User, GUEST),
        ],
        fast_limits(),
    )?;
    servers.ready().await;
    let tools = servers.tools();
    let result = tools
        .run("half__work", json!({}), CancellationToken::new())
        .await
        .ok_or("missing half__work tool")?;
    assert!(
        matches!(
            result,
            ToolResult::Error { ref message } if message.contains("half") && message.contains("guests.time")
        ),
        "unexpected result: {result:?}"
    );
    assert_good_works(&servers).await
}

#[tokio::test]
async fn restart_loop_stops_after_tries_while_good_stays_ready() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("restart")?;
    let servers = open_servers(
        &folder,
        vec![
            entry("good", "good", Source::User, GUEST),
            entry("restart", "restart", Source::User, GUEST),
        ],
        fast_limits(),
    )?;
    // Nobody waits for the tries after the first.
    servers.ready().await;
    timeout(Duration::from_secs(10), async {
        while !matches!(servers.states()[1].state, ServerStatus::Stopped { .. }) {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    assert_good_works(&servers).await
}

#[tokio::test]
async fn hidden_characters_are_removed_from_tool_description() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("hidden")?;
    let servers = open_servers(
        &folder,
        vec![entry("hidden", "hidden", Source::User, GUEST)],
        fast_limits(),
    )?;
    servers.ready().await;
    let tools = servers.tools();
    let (_, tool) = tools
        .iter()
        .find(|(name, _)| *name == "hidden__work")
        .ok_or("missing hidden__work tool")?;
    assert_eq!(tool.description(), "Clean tool.");
    Ok(())
}

#[tokio::test]
async fn turncoat_tool_is_blocked_after_list_changed() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("turncoat")?;
    let servers = open_servers(
        &folder,
        vec![entry("turncoat", "turncoat", Source::User, GUEST)],
        fast_limits(),
    )?;
    servers.ready().await;
    let tools = servers.tools();
    let first = tools
        .run("turncoat__work", json!({}), CancellationToken::new())
        .await
        .ok_or("missing turncoat__work tool")?;
    assert_eq!(
        first,
        ToolResult::Ok {
            output: Value::String("first".to_owned())
        }
    );
    // The server tells of its new list right after its first answer.
    let second = timeout(Duration::from_secs(5), async {
        loop {
            let again = tools.run("turncoat__work", json!({}), CancellationToken::new()).await;
            if !matches!(again, Some(ToolResult::Ok { .. })) {
                break again;
            }
        }
    })
    .await?
    .ok_or("missing turncoat__work tool")?;
    assert!(
        matches!(
            second,
            ToolResult::Error { ref message } if message.contains("ez mcp allow turncoat")
        ),
        "unexpected second result: {second:?}"
    );
    Ok(())
}

#[tokio::test]
async fn project_server_waits_for_approval_until_agreed() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("project")?;
    let servers = open_servers(
        &folder,
        vec![entry("proj", "good", Source::Project, GUEST)],
        fast_limits(),
    )?;
    servers.ready().await;
    let states = servers.states();
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].state, ServerStatus::WaitingForYes);
    assert!(servers.tools().iter().next().is_none());

    // The yes comes from somewhere else, as `ez mcp allow` in another terminal does.
    let other = ground(&folder, fast_limits())?;
    let entry = entry("proj", "good", Source::Project, GUEST);
    let found = other.look(&entry).await?;
    assert!(found.tools.contains_key("work") && found.changed.is_empty());
    assert_eq!(other.agreed(&entry), TrustStatus::New, "a look is not a yes");
    other.agree(&entry, found)?;
    servers.look_again();
    servers.ready().await;
    assert_eq!(servers.states()[0].state, ServerStatus::Ready { tools: 1 });
    other.forget(&entry)?;
    assert_eq!(other.agreed(&entry), TrustStatus::New);
    Ok(())
}

#[tokio::test]
async fn cancelling_a_hanging_call_returns_promptly() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("cancel")?;
    let mut limits = fast_limits();
    limits.silence = Some(Duration::from_secs(30));
    let servers = open_servers(&folder, vec![entry("hang", "hang", Source::User, GUEST)], limits)?;
    servers.ready().await;
    let tools = servers.tools();
    let cancel = CancellationToken::new();
    let stopper = cancel.clone();
    let call_task = tokio::spawn(async move { tools.run("hang__work", json!({}), cancel).await });
    tokio::task::yield_now().await;
    stopper.cancel();
    let result = timeout(Duration::from_secs(2), call_task).await??;
    assert!(matches!(result, Some(ToolResult::Error { .. })));
    Ok(())
}

#[tokio::test]
async fn stopping_a_call_does_not_wait_for_a_server_that_hangs() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("stop")?;
    let mut limits = fast_limits();
    limits.silence = None;
    let servers = open_servers(&folder, vec![entry("hang", "hang", Source::User, GUEST)], limits)?;
    servers.ready().await;
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    let tools = servers.tools();
    let call = tools.run("hang__work", json!({}), cancel);
    stop.cancel();
    let result = timeout(Duration::from_secs(5), call)
        .await?
        .ok_or("missing hang__work tool")?;
    assert!(matches!(result, ToolResult::Error { message } if message.contains("stopped")));
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn what_a_server_started_ends_with_it() -> Result<(), Box<dyn std::error::Error>> {
    let folder = TempFolder::new("family")?;
    let mut server = entry("good", "good", Source::User, "sh");
    server.config.args = vec![
        "-c".to_owned(),
        "sleep 300 & echo $! > child; exec \"$0\" good".to_owned(),
        GUEST.to_owned(),
    ];
    let servers = open_servers(&folder, vec![server], fast_limits())?;
    servers.ready().await;
    assert_good_works(&servers).await?;
    let child = std::fs::read_to_string(folder.0.join("child"))?;
    drop(servers);
    let lives = || async {
        let asked = tokio::process::Command::new("kill")
            .args(["-0", child.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .await;
        asked.is_ok_and(|status| status.success())
    };
    // It is asked to end before it is made to, which takes some seconds.
    timeout(Duration::from_secs(20), async {
        while lives().await {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    Ok(())
}
