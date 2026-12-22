//! Ways a command or a path has been written to slip past a rule.

use std::path::Path;

use ez_core::{CallCheck, Decision, PermissionMode, PermissionRules, check_permission};
use serde_json::json;

fn shell(allow: &[&str], deny: &[&str], mode: PermissionMode, command: &str) -> Decision {
    let list = |rules: &[&str]| rules.iter().map(|rule| (*rule).to_owned()).collect();
    let rules = PermissionRules {
        mode,
        allow: list(allow),
        deny: list(deny),
    };
    let input = json!({ "command": command });
    let call = CallCheck {
        name: "shell",
        input: &input,
        cwd: Path::new("/tmp/project"),
        untrusted: false,
    };
    check_permission(&rules, call)
}

#[test]
fn a_second_command_cannot_hide_from_an_allow_rule() {
    for command in [
        "echo $'\\'' ; rm -rf ~ #'",
        "echo a # it's\nrm -rf ~",
        "echo <<'E'\necho it's\nE\nrm -rf ~ #'",
        "echo <<-E\n\techo 'a\n\tE\nrm -rf ~",
        "echo a\n 2>&1# rm -rf ~",
        "echo {#a | rm -rf ~",
        "echo \\ # | rm -rf ~",
        "echo a \\\n# it's\nrm -rf ~ #'",
        "echo a\r# | rm -rf ~",
        "echo 'open\nrm -rf ~",
        "echo a &\nrm -rf ~",
        "echo a <(rm -rf ~)",
        "echo a >! ~/.zshrc",
        "echo a &> ~/.zshrc",
        "echo \"`rm -rf ~`\"",
    ] {
        let decision = shell(&["echo *"], &[], PermissionMode::Build, command);
        assert!(matches!(decision, Decision::Ask(_)), "{command:?} gave {decision:?}");
    }
    for command in ["echo a#b", "echo 'it # is'", "echo a # why\necho b", "echo \"it's\""] {
        let decision = shell(&["echo *"], &[], PermissionMode::Build, command);
        assert_eq!(decision, Decision::Allow, "{command:?}");
    }
}

#[test]
fn a_refused_command_stays_refused_however_it_is_written() {
    for command in [
        "rm -rf build",
        "rm   -rf build",
        "/bin/rm -rf build",
        "\\rm -rf build",
        "'rm' -rf build",
        "r\"m\" -rf build",
        "sudo rm -rf build",
        "sudo -u root rm -rf build",
        "env A=1 rm -rf build",
        "A=1 B='x y' rm -rf build",
        "command rm -rf build",
        "nohup rm -rf build",
        "find . | xargs rm -rf build",
        "bash -c 'cd x && rm -rf build'",
        "sh -lc \"rm -rf build\"",
        "eval 'rm -rf build'",
        "echo \"$(echo \"a\"; rm -rf build)\"",
        "echo && \\\n rm \\\n -rf build",
        "echo; 2>&1 rm -rf build",
        "if true; then rm -rf build; fi",
        "! rm -rf build",
        "find . -name x -exec rm -rf build +",
        "<<<x rm -rf build",
        "bash <<E\nrm -rf build\nE",
        "echo $'\\'' ; rm -rf build #'",
        "echo a # it's\nrm -rf build",
    ] {
        let decision = shell(&["*"], &["rm -rf *"], PermissionMode::Auto, command);
        assert!(
            matches!(decision, Decision::Deny { .. }),
            "{command:?} gave {decision:?}"
        );
    }
    for command in [
        "echo 'rm -rf build'",
        "git commit -m 'no more rm -rf here'",
        "ls rm -rf",
    ] {
        let decision = shell(&[], &["rm -rf *"], PermissionMode::Auto, command);
        assert_eq!(decision, Decision::Allow, "{command:?}");
    }
}
