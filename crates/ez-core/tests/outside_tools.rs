//! What the rules say about a tool that is not part of ez.

use std::path::Path;

use ez_core::{CallCheck, Decision, check_permission, question};
use ez_protocol::{PermissionMode, PermissionRules};
use serde_json::{Value, json};

const MODES: [PermissionMode; 4] = [
    PermissionMode::Ask,
    PermissionMode::Build,
    PermissionMode::Auto,
    PermissionMode::Bypass,
];

fn decide(mode: PermissionMode, allow: &[&str], deny: &[&str], input: &Value) -> Decision {
    let list = |rules: &[&str]| rules.iter().map(|&rule| rule.to_owned()).collect();
    let rules = PermissionRules {
        mode,
        allow: list(allow),
        deny: list(deny),
        ..PermissionRules::default()
    };
    let call = CallCheck {
        name: "linear__create_issue",
        input,
        cwd: Path::new("/work"),
        untrusted: false,
        sandbox: true,
    };
    check_permission(&rules, call)
}

#[test]
fn it_never_runs_without_a_yes_a_check_or_a_rule() {
    let input = json!({ "title": "x" });
    let [ask, build, auto, bypass] = MODES.map(|mode| decide(mode, &[], &[], &input));
    assert!(matches!(ask, Decision::Ask(_)) && matches!(build, Decision::Ask(_)));
    assert!(matches!(auto, Decision::Check(_)));
    assert_eq!(bypass, Decision::Allow);
}

#[test]
fn a_rule_names_the_tool_or_its_server() {
    let input = json!({ "path": "src/lib.rs" });
    for rule in ["linear__create_issue", "linear__*"] {
        assert_eq!(
            decide(PermissionMode::Ask, &[rule], &[], &input),
            Decision::Allow,
            "{rule}"
        );
        for mode in MODES {
            let refused = decide(mode, &["*"], &[rule], &input);
            assert!(matches!(refused, Decision::Deny { .. }), "{rule} {mode:?}");
        }
    }
    let other = decide(PermissionMode::Ask, &["github__*"], &[], &input);
    assert!(matches!(other, Decision::Ask(_)));
}

#[test]
fn a_rule_for_a_folder_allows_our_tools_only_and_a_ban_counts_for_all() {
    let input = json!({ "path": "src/lib.rs" });
    let allowed = decide(PermissionMode::Build, &["src/*"], &[], &input);
    assert!(matches!(allowed, Decision::Ask(_)));
    let banned = decide(PermissionMode::Bypass, &[], &["src/*"], &input);
    assert!(matches!(banned, Decision::Deny { .. }));
}

#[test]
fn a_ban_on_an_outside_tool_leaves_commands_alone() {
    let rules = PermissionRules {
        deny: vec!["linear__*".to_owned()],
        ..PermissionRules::default()
    };
    let call = CallCheck {
        name: "shell",
        input: &json!({ "command": "$EDITOR notes.txt" }),
        cwd: Path::new("/work"),
        untrusted: false,
        sandbox: true,
    };
    assert_eq!(check_permission(&rules, call), Decision::Fenced);
}

#[test]
fn the_question_shows_everything_that_is_sent() {
    let asked = question(
        "linear__create_issue",
        "",
        &json!({ "title": "Broken login", "team": "app" }),
        false,
    );
    assert_eq!(
        (asked.verb.as_str(), asked.target.as_str()),
        ("use", "linear__create_issue")
    );
    let detail = asked.detail.join("\n");
    assert!(
        detail.contains("Broken login") && detail.contains("\"team\""),
        "{detail}"
    );
}
