//! What the permission check asks about, and what deny rules see through.

use std::path::Path;

use ez_core::{CallCheck, Decision, check_permission};
use ez_protocol::{PermissionMode, PermissionRules};
use serde_json::json;

fn shell(allow: &[&str], deny: &[&str], mode: PermissionMode, command: &str) -> Decision {
    let list = |rules: &[&str]| rules.iter().map(|rule| (*rule).to_owned()).collect();
    let rules = PermissionRules {
        mode,
        sandbox: true,
        allow: list(allow),
        deny: list(deny),
    };
    let input = json!({ "command": command });
    let call = CallCheck {
        name: "shell",
        input: &input,
        cwd: Path::new("/tmp/project"),
        untrusted: false,
        sandbox: false,
    };
    check_permission(&rules, call)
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

#[test]
fn more_files_hold_secrets_but_the_sandbox_still_leaves_build_files_open() {
    for path in [
        ".git-credentials",
        "api/.npmrc",
        ".pypirc",
        "sub/.envrc",
        ".cargo/credentials.toml",
        "home/.cargo/credentials.toml",
        ".git/config",
        "sub/.git/worktrees/x/config",
        "sub/.git/worktrees/x/config.worktree",
    ] {
        assert!(ez_core::holds_secrets(path), "{path}");
    }
    for path in ["src/config.rs", "cargo/credentials.toml", ".git/HEAD", ".gitignore"] {
        assert!(!ez_core::holds_secrets(path), "{path}");
    }
    let closed = ez_core::closed_patterns(&PermissionRules::default());
    for name in [
        ".npmrc",
        ".pypirc",
        ".git-credentials",
        ".envrc",
        ".git/config",
        ".cargo/credentials.toml",
    ] {
        assert!(
            !closed.secrets.contains(&name.to_owned()),
            "{name} stays open to commands"
        );
    }
}

#[test]
fn edit_and_write_ask_before_changing_secrets_or_instructions() {
    let project = Path::new("/tmp/project");
    let rules = |mode| PermissionRules {
        mode,
        sandbox: true,
        allow: Vec::new(),
        deny: Vec::new(),
    };
    let paths = [
        ".env",
        "api/.env.local",
        "certs/live.pem",
        ".npmrc",
        ".pypirc",
        ".git-credentials",
        ".envrc",
        ".cargo/credentials.toml",
        ".git/config",
        ".git/worktrees/x/config.worktree",
        "AGENTS.md",
        "sub/CLAUDE.md",
        "docs/GEMINI.md",
        "x/.cursorrules",
        "pkg/.github/copilot-instructions.md",
        ".claude/CLAUDE.md",
    ];
    for path in paths {
        for name in ["edit", "write"] {
            let build = on_path(&rules(PermissionMode::Build), project, name, path);
            assert!(
                matches!(&build, Decision::Ask(question) if question.verb == name),
                "{name} {path} in Build gave {build:?}"
            );
            let auto = on_path(&rules(PermissionMode::Auto), project, name, path);
            assert!(
                matches!(&auto, Decision::Check(question) if question.verb == name),
                "{name} {path} in Auto gave {auto:?}"
            );
        }
    }
    for path in ["src/main.rs", ".gitignore", "notes.md"] {
        for name in ["edit", "write"] {
            assert_eq!(
                on_path(&rules(PermissionMode::Build), project, name, path),
                Decision::Allow,
                "{name} {path}"
            );
            assert_eq!(
                on_path(&rules(PermissionMode::Auto), project, name, path),
                Decision::Allow,
                "{name} {path}"
            );
        }
    }
    assert_eq!(
        on_path(&rules(PermissionMode::Bypass), project, "edit", ".env"),
        Decision::Allow
    );
}

/// Commands that bash runs as one the rule beside them names.
const HIDDEN: [(&str, &str); 78] = [
    ("echo${IFS}X", "echo X"),
    ("git $IFS push", "git push*"),
    ("git ${IFS} push", "git push*"),
    ("git ${IFS:-x} push", "git push*"),
    ("pu$@sh", "push*"),
    ("pu$1sh", "push*"),
    ("a=push; git $a", "git push*"),
    ("export a=push; git $a", "git push*"),
    ("local a=push; git $a", "git push*"),
    ("git ${x:-push}", "git push*"),
    ("git ${x-push}", "git push*"),
    ("git ${x:+push}", "git push*"),
    ("x=\"push origin\"; git $x", "git push*"),
    ("x=push; git \"$x\"", "git push*"),
    ("x=push; y=$x; git $y", "git push*"),
    ("x='a\\'; y=push; git $y", "git push*"),
    ("echo \"x\"#; a=push; git $a", "git push*"),
    ("a=git; $a push", "git push*"),
    ("git pu\\\nsh", "git push*"),
    ("git {push,origin}", "git push*"),
    ("{git,push}", "git push*"),
    ("git $(echo push)", "git push*"),
    ("git `echo push`", "git push*"),
    ("$(echo git) push", "git push*"),
    ("git $'pu\\x73h'", "git push*"),
    ("/usr/bin/gi? push", "git push*"),
    ("sudo $a push", "git push*"),
    ("bash -c \"$a\"", "git push*"),
    ("echo \"${x:-$(git push)}\"", "git push*"),
    ("bash <<E\na=push\ngit $a\nE", "git push*"),
    ("find . -exec $a {} +", "git push*"),
    ("</dev/null git push", "git push*"),
    ("echo 'git pu\"\"sh' | bash", "git push*"),
    ("echo 'git pu\"\"sh' | sudo sh -x", "git push*"),
    ("bash <<< 'git pu\"\"sh'", "git push*"),
    ("bash <(echo 'git pu\"\"sh')", "git push*"),
    ("echo 'git pu\"\"sh' > >(bash)", "git push*"),
    ("echo push | xargs git", "git push*"),
    ("echo push | xargs -I% git %", "git push*"),
    ("echo push | sudo xargs git", "git push*"),
    ("sudo env -S 'git pu\"\"sh'", "git push*"),
    ("su me -c 'git pu\"\"sh'", "git push*"),
    ("env -S 'git pu\"\"sh'", "git push*"),
    ("bash <<E\ngit \\\npush\nE", "git push*"),
    ("cat <<\"E F\"\nE\n'\nE F\ngit $x #'", "git push*"),
    ("cat <<E\n\tE\n'\nE\ngit $x #'", "git push*"),
    ("echo $(case x in x) git $a;; esac)", "git push*"),
    ("bash -c \"echo $a\"", "git push*"),
    ("find . -exec sudo $a push +", "git push*"),
    ("git {push,\"a b\"}", "git push*"),
    ("git {\"a b\",push}", "git push*"),
    ("echo {a,b ; git $a }", "git push*"),
    ("echo {'a' ; git $a }", "git push*"),
    ("echo $((1<<2))\ngit $b\n2", "git push*"),
    ("((x=1<<2))\ngit $b\n2", "git push*"),
    ("a[1<<2]=x\ngit $b\n2", "git push*"),
    ("sudo nice $a push", "git push*"),
    ("sudo timeout 5 $a push", "git push*"),
    ("sudo >x $a push", "git push*"),
    ("a='git push '; $a/foo", "git push*"),
    ("a+=x git push", "git push*"),
    ("\"$dir\"/git push", "git push*"),
    ("\"$dir/$a\" push", "git push*"),
    ("echo git | xargs -I% % push", "git push*"),
    ("a+=x $b push", "git push*"),
    ("a[0]=x $b push", "git push*"),
    (". /dev/stdin <<E\ngit $a\nE", "git push*"),
    ("trap 'git push' EXIT", "git push*"),
    ("echo =(git $a)", "git push*"),
    ("a=(push); git ${a[0]}", "git push*"),
    ("f() { git \"$@\"; }; f push", "git push*"),
    (
        "sh -c \"sh -c 'sh -c \\\"sh -c \\\\\\\"sudo git push\\\\\\\"\\\"'\"",
        "git push*",
    ),
    ("rm *", "rm *.o"),
    ("rm b?ild/x", "rm build*"),
    ("rm [a-c]uild", "rm build*"),
    ("sudo rm *", "rm *.o"),
    ("bash -c 'rm *'", "rm *.o"),
    ("url=https://a.example/b; curl \"$url\"", "curl https://a.example/*"),
];
#[test]
fn deny_rules_find_commands_behind_variables() {
    for (command, deny) in HIDDEN {
        let decision = shell(&["*"], &[deny], PermissionMode::Bypass, command);
        assert!(
            matches!(decision, Decision::Deny { .. }),
            "{command:?} with {deny:?} gave {decision:?}"
        );
    }
}

/// Commands that leave something open and still cannot be `git push`.
const HARMLESS: [&str; 32] = [
    "git '$IFS' push",
    "git \\$IFS push",
    "git log $a",
    "echo $HOME ${x:-y} $(date) {a,b}",
    "cargo test --package \"$name\" | tee \"$log\"",
    "for f in *.rs; do echo \"$f\"; done",
    "cat <<'E'\n$a push\nE",
    "cat <<E > notes\nit's `date`, \"$a\" and $b push\nE",
    "cat <<'E'\nuse `a\nE",
    "bash scripts/test.sh \"$name\"",
    "ls | grep bash",
    "\"$dir/run.sh\" now",
    "\"$(pwd)\"/run.sh now",
    "ls | xargs -r tail -n 1",
    "command -v bash",
    "git log | bash scripts/count.sh",
    "find . -name '*.o' | xargs -I{} cp {} out",
    "rg -l foo | xargs sed -i s/a/b/",
    "case $x in a) echo b;; *) (echo c);; esac",
    "awk '{print $1}' x",
    "[ -n \"$x\" ] && echo yes",
    "time ls $x",
    "FOO=$x cargo build",
    "echo a > $out",
    "find . -name '*.rs' -exec grep -n foo {} +",
    "a=(x $y); echo ${a[0]}",
    "echo $((1 + 2))",
    "curl -d '{\"a\": 1}' localhost",
    "ls *.rs src/*",
    "git add *",
    "[ -f x ] && ls [ab]*",
    "git commit -m 'a * b?'",
];

#[test]
fn deny_rules_leave_other_commands_alone() {
    for command in HARMLESS {
        let decision = shell(&["*"], &["git push*"], PermissionMode::Bypass, command);
        assert_eq!(decision, Decision::Allow, "{command:?}");
    }
}
