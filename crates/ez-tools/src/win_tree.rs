//! Ending a process and everything it started on Windows.

use std::process::Stdio;

use tokio::process::Command;

/// Ends the process tree rooted at `pid`, if it is still there.
pub(crate) async fn kill_tree(pid: Option<u32>) {
    let Some(pid) = pid else {
        return;
    };
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
}
