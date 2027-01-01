//! What a command starts with: the terminal's settings, but not its keys.

use crate::support::{TempDir, context};
use ez_protocol::ToolResult;
use ez_tools::{ShellTool, Tool};
use serde_json::json;

#[tokio::test]
async fn keys_in_the_environment_never_reach_the_command() {
    let dir = TempDir::new("shell-secret-env");
    let mut ctx = context(&dir.path);
    ctx.env = ez_protocol::Environment::from(vec![
        ("PATH".to_owned(), std::env::var("PATH").unwrap_or_default()),
        ("OPENROUTER_API_KEY".to_owned(), "sk-or-secret".to_owned()),
        ("GH_TOKEN".to_owned(), "ghp_secret".to_owned()),
    ]);
    let result = ShellTool
        .run(
            json!({ "command": "echo ${OPENROUTER_API_KEY:-none} ${GH_TOKEN:-none} ${PATH:+path}" }),
            &ctx,
        )
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("none none path\n")
        }
    );
}

#[tokio::test]
async fn a_command_learns_that_ez_runs_it() {
    let dir = TempDir::new("shell-ai-agent");
    let mut ctx = context(&dir.path);
    ctx.env = ez_protocol::Environment::from(vec![
        ("PATH".to_owned(), std::env::var("PATH").unwrap_or_default()),
        ("AI_AGENT".to_owned(), "another-harness".to_owned()),
    ]);
    let result = ShellTool.run(json!({ "command": "echo $AI_AGENT" }), &ctx).await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("ezcode\n")
        }
    );
}
