//! Windows path spellings that permission rules must treat as the same file.

#![cfg(windows)]

use std::path::{Path, PathBuf};

use ez_core::{CallCheck, Decision, PermissionMode, PermissionRules, check_permission};
use serde_json::json;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ez-windows-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        assert!(std::fs::create_dir_all(path.join("project/.git")).is_ok());
        Self(path)
    }

    fn file(&self, path: &str, text: &str) -> PathBuf {
        let path = self.0.join(path);
        let _ = path.parent().map(std::fs::create_dir_all);
        assert!(std::fs::write(&path, text).is_ok());
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn on_path(rules: &PermissionRules, cwd: &Path, name: &str, path: &str) -> Decision {
    let input = json!({ "path": path });
    let call = CallCheck {
        name,
        input: &input,
        cwd,
        untrusted: false,
        sandbox: false,
    };
    check_permission(rules, call)
}

#[cfg(windows)]
#[test]
fn windows_paths_are_normalized_for_rules_and_files_that_run_later() {
    let folder = Folder::new("windows-rules");
    let project = folder.0.join("project");
    folder.file("project/src/a.txt", "one");
    let build = PermissionRules::default();
    for path in [
        ".git/hooks/pre-commit",
        ".git\\hooks\\pre-commit",
        ".GIT\\hooks\\pre-commit",
        ".vscode/tasks.json",
        ".vscode\\tasks.json",
        ".ez/config.jsonc",
        ".ez\\config.jsonc",
    ] {
        let decision = on_path(&build, &project, "write", path);
        assert!(matches!(decision, Decision::Ask(_)), "{path} gave {decision:?}");
    }
    let deny = PermissionRules {
        deny: vec!["edit src/*".to_owned()],
        ..PermissionRules::default()
    };
    for path in ["src/a.txt", "src\\a.txt", "SRC/a.txt", "SRC\\A.TXT"] {
        let decision = on_path(&deny, &project, "edit", path);
        assert!(matches!(decision, Decision::Deny { .. }), "{path} gave {decision:?}");
    }
    let deny_upper = PermissionRules {
        deny: vec!["edit SRC/*".to_owned()],
        ..PermissionRules::default()
    };
    let decision = on_path(&deny_upper, &project, "edit", "src\\a.txt");
    assert!(matches!(decision, Decision::Deny { .. }), "{decision:?}");
    let allow = PermissionRules {
        mode: PermissionMode::Ask,
        sandbox: true,
        allow: vec!["edit src/*".to_owned()],
        deny: Vec::new(),
    };
    let decision = on_path(&allow, &project, "edit", "SRC\\a.txt");
    assert_eq!(decision, Decision::Allow);
}

#[cfg(windows)]
#[test]
fn windows_spellings_of_a_secret_file_ask() {
    let folder = Folder::new("windows-secrets");
    let project = folder.0.join("project");
    folder.file("project/.env", "TOKEN=one");
    folder.file("project/sub/.env", "TOKEN=two");
    let rules = PermissionRules::default();
    for path in [
        ".env",
        ".ENV",
        ".env.",
        ".env::$DATA",
        "sub/.env.",
        "sub/.env::$DATA",
        "sub\\..\\.env",
    ] {
        let decision = on_path(&rules, &project, "read", path);
        assert!(matches!(decision, Decision::Ask(_)), "{path} gave {decision:?}");
    }
    let output = std::process::Command::new("cmd")
        .args(["/C", "for %I in (.env) do @echo %~sI"])
        .current_dir(&project)
        .output();
    if let Ok(output) = output {
        let short = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if !short.is_empty() && !short.eq_ignore_ascii_case(".env") {
            let decision = on_path(&rules, &project, "read", &short);
            assert!(matches!(decision, Decision::Ask(_)), "{short} gave {decision:?}");
        }
    }
}
