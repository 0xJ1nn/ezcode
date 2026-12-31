//! A turn that goes on with a server which ended and was started again.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ez_core::MemoryStore;
use ez_ext::{ConnectionLimits, Ground, ServerEntry, ServerStatus, Servers, SignIns, Source, Trust};
use ez_protocol::{Environment, McpServer, ToolResult};
use serde_json::{Value, json};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

type Fallible = Result<(), Box<dyn std::error::Error>>;

const GUEST: &str = env!("CARGO_BIN_EXE_ez-test-guest");

struct TempFolder(PathBuf);

impl TempFolder {
    fn new(label: &str) -> Result<Self, std::io::Error> {
        let path = std::env::temp_dir().join(format!("ez-ext-{label}-{}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open(folder: &TempFolder, command: &str, args: &[&str]) -> Result<Servers, Box<dyn std::error::Error>> {
    let ground = Ground {
        trust: Trust::open(folder.0.join("trust.json"))?,
        sign_ins: SignIns::new(folder.0.clone(), Arc::new(MemoryStore::default())),
        limits: ConnectionLimits {
            start: Some(Duration::from_secs(5)),
            silence: Some(Duration::from_secs(5)),
            tries: Some(2),
            size: None,
            backoff: vec![Duration::from_millis(20)],
        },
        env: Environment::current(),
        folder: folder.0.clone(),
        logs: folder.0.join("logs"),
    };
    let entry = ServerEntry {
        name: "crash".to_owned(),
        source: Source::User,
        config: McpServer {
            command: Some(command.to_owned()),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            ..McpServer::default()
        },
    };
    Ok(Servers::open(vec![entry], &ground))
}

#[tokio::test]
async fn a_turn_uses_a_server_that_came_back() -> Fallible {
    let folder = TempFolder::new("comes-back")?;
    let servers = open(&folder, GUEST, &["crash"])?;
    servers.ready().await;
    // The tools of a turn are taken once, when it starts.
    let tools = servers.tools();
    let ended = tools.run("crash__work", json!({}), CancellationToken::new()).await;
    assert!(matches!(ended, Some(ToolResult::Error { .. })), "{ended:?}");
    let answer = timeout(Duration::from_secs(10), async {
        loop {
            let input = json!({ "input": "ping" });
            match tools.run("crash__work", input, CancellationToken::new()).await {
                Some(ToolResult::Ok { output }) => break output,
                Some(_) | None => tokio::task::yield_now().await,
            }
        }
    })
    .await?;
    assert_eq!(answer, Value::String("ok:ping".to_owned()));
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn a_server_that_came_back_with_another_tool_is_not_used() -> Fallible {
    let folder = TempFolder::new("comes-back-changed")?;
    let script = "if [ -e been ]; then exec \"$0\" hidden; fi; touch been; exec \"$0\" crash";
    let servers = open(&folder, "/bin/sh", &["-c", script, GUEST])?;
    servers.ready().await;
    let tools = servers.tools();
    tools.run("crash__work", json!({}), CancellationToken::new()).await;
    timeout(Duration::from_secs(10), async {
        while servers.states()[0].state != ServerStatus::Changed {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    let input = json!({ "input": "ping" });
    let refused = tools.run("crash__work", input, CancellationToken::new()).await;
    assert_eq!(
        refused,
        Some(ToolResult::Error {
            message: "MCP server `crash` waits for the user: ez mcp allow crash".to_owned()
        })
    );
    Ok(())
}
