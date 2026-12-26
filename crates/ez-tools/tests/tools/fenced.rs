//! Commands in the sandbox, as the shell tool runs them.

use crate::support::{TempDir, context};
use ez_tools::{ShellTool, Tool};
use serde_json::json;

#[tokio::test]
async fn a_fenced_command_waits_for_an_answer_without_losing_its_time() {
    if !ez_sandbox::is_available() {
        return;
    }
    let dir = TempDir::new("shell-sites");
    for (allow, expected) in [(true, "502"), (false, "[not allowed to reach: 127.0.0.1:9]")] {
        let mut ctx = context(&dir.path);
        ctx.fence = Some(ez_sandbox::Fence {
            root: dir.path.clone(),
            home: dir.path.join("home"),
            readable: Vec::new(),
            temporary: Vec::new(),
            secrets: Vec::new(),
            copies: Vec::new(),
            allowed: Vec::new(),
            denied: Vec::new(),
            proxy: None,
        });
        ctx.sites = Some(ez_tools::Sites::new(std::sync::Arc::new(move |_| {
            Box::pin(async move {
                tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
                allow
            })
        })));
        // Nothing listens on port 9, so what comes back is the proxy's own answer.
        let command = "curl -sS --noproxy '' -o /dev/null -w '%{http_code}' http://127.0.0.1:9/";
        let result = ShellTool
            .run(json!({ "command": command, "timeout_seconds": 1 }), &ctx)
            .await;
        let text = format!("{result:?}");
        assert!(text.contains(expected), "{text}");
        assert!(!text.contains("timed out"), "{text}");
    }
}
