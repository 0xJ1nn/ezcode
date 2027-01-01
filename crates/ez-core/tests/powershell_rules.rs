//! PowerShell lines a deny rule must still see on Windows.
#![cfg(windows)]

use std::path::Path;

use ez_core::{CallCheck, Decision, check_permission};
use ez_protocol::{PermissionMode, PermissionRules};
use serde_json::json;

fn shell(allow: &[&str], deny: &[&str], command: &str) -> Decision {
    let list = |rules: &[&str]| rules.iter().map(|rule| (*rule).to_owned()).collect();
    let rules = PermissionRules {
        mode: PermissionMode::Bypass,
        sandbox: false,
        allow: list(allow),
        deny: list(deny),
    };
    let input = json!({ "command": command });
    let call = CallCheck {
        name: "shell",
        input: &input,
        cwd: Path::new("C:\\work"),
        untrusted: false,
        sandbox: false,
    };
    check_permission(&rules, call)
}

#[test]
fn deny_rules_read_powershell_wrappers_and_separators() {
    for command in [
        "git push origin",
        "& git push",
        "git push; echo done",
        "git push | Out-Null",
        "GIT PUSH origin",
        "git pu`sh",
        "powershell -Command \"git push\"",
        "pwsh -c 'git push'",
        "cmd /c git push",
        "cmd /k \"git push\"",
        "Invoke-Expression 'git push'",
        "iex 'git push'",
        "& { git push }",
        "$a = 'git'; & $a push",
        "& $tool push",
        "$(echo git) push",
        "git $(Write-Output push)",
        "git pu`\nsh origin",
        "git`\n push origin",
        "& 'C:\\Program Files\\Git\\bin\\git.exe' push origin",
        "& .\\git.exe push origin",
        "Start-Process git -ArgumentList push",
    ] {
        let decision = shell(&["*"], &["git push*"], command);
        assert!(
            matches!(decision, Decision::Deny { .. }),
            "{command:?} gave {decision:?}"
        );
    }
}

#[test]
fn deny_rules_ignore_case_in_powershell_commands_and_variables() {
    for rule in ["git push*", "GIT PUSH*"] {
        let decision = shell(&["*"], &[rule], "$a = 'git'; & $a push");
        assert!(matches!(decision, Decision::Deny { .. }), "{rule:?} gave {decision:?}");
    }
}

#[test]
fn powershell_aliases_are_covered_by_common_deny_rules() {
    for command in [
        "Remove-Item -Recurse build",
        "del build",
        "rm -Recurse build",
        "rd build",
    ] {
        let decision = shell(&["*"], &["rm *"], command);
        assert!(
            matches!(decision, Decision::Deny { .. }),
            "{command:?} gave {decision:?}"
        );
    }
    let decision = shell(&["*"], &["curl *"], "Invoke-WebRequest https://example.com");
    assert!(matches!(decision, Decision::Deny { .. }), "{decision:?}");
}

#[test]
fn harmless_powershell_lines_stay_allowed() {
    for command in [
        "Get-ChildItem",
        "echo hello",
        "Write-Output \"git push\"",
        "Start-Sleep -Seconds 1; Write-Output done",
    ] {
        let decision = shell(&["*"], &["git push*"], command);
        assert_eq!(decision, Decision::Allow, "{command:?}");
    }
}
