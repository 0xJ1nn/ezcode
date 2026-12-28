//! The search tool passes over a closed file also when it is named as the path.

use ez_tools::{ClosedFiles, Context, SearchTool, Tool};
use serde_json::json;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn a_closed_file_named_as_the_path_is_passed_over() {
    let dir = std::env::temp_dir().join(format!("ez-search-closed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(dir.join(".git")).is_ok());
    assert!(std::fs::write(dir.join(".git/config"), "needle\n").is_ok());
    let ctx = Context {
        cwd: dir.clone(),
        cancel: CancellationToken::new(),
        env: ez_protocol::Environment::current(),
        readable: Vec::new(),
        closed: ClosedFiles::new(|path| path == ".git/config"),
        fence: None,
        sites: None,
    };
    for input in [
        json!({ "pattern": "needle", "path": ".git/config" }),
        json!({ "glob": "*", "path": ".git/config" }),
    ] {
        let result = SearchTool.run(input, &ctx).await;
        assert_eq!(
            result,
            ez_protocol::ToolResult::Ok {
                output: json!("no matches")
            }
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
