//! Ways a command or a path has been written to slip past a rule.

use std::path::{Path, PathBuf};

use ez_core::agents_md::load_agents_md;
use ez_core::{CallCheck, Decision, PermissionMode, PermissionRules, check_permission};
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
        let decision = shell(&["*"], &["rm -rf *"], PermissionMode::Bypass, command);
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
        let decision = shell(&[], &["rm -rf *"], PermissionMode::Bypass, command);
        assert_eq!(decision, Decision::Allow, "{command:?}");
    }
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ez-dodges-{name}-{}", std::process::id()));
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

#[cfg(unix)]
#[test]
fn a_link_is_the_file_it_leads_to() {
    let folder = Folder::new("links");
    let secret = folder.file("project/keys/live.txt", "x");
    let project = folder.0.join("project");
    assert!(std::os::unix::fs::symlink(&secret, project.join("notes.txt")).is_ok());
    assert!(std::os::unix::fs::symlink(project.join("keys"), project.join("docs")).is_ok());
    let deny = PermissionRules {
        deny: vec!["keys/*".to_owned()],
        ..PermissionRules::default()
    };
    for path in ["keys/live.txt", "notes.txt", "docs/live.txt", "docs/new.txt"] {
        let decision = on_path(&deny, &project, "write", path);
        assert!(matches!(decision, Decision::Deny { .. }), "{path} gave {decision:?}");
    }
    let allow = PermissionRules {
        mode: PermissionMode::Ask,
        sandbox: true,
        allow: vec!["notes.txt".to_owned()],
        deny: Vec::new(),
    };
    let decision = on_path(&allow, &project, "write", "notes.txt");
    let named = matches!(&decision, Decision::Ask(question) if question.target == "notes.txt → keys/live.txt");
    assert!(named, "a rule for the link covered the file: {decision:?}");
}

#[test]
fn build_asks_before_it_changes_what_runs_later() {
    let build = PermissionRules::default();
    let project = Path::new("/tmp/project");
    for path in ["./x/../.git/config", ".GIT/config", "sub/.envrc"] {
        let decision = on_path(&build, project, "write", path);
        assert!(matches!(decision, Decision::Ask(_)), "{path} gave {decision:?}");
        assert!(
            matches!(on_path(&build, project, "read", path), Decision::Ask(_)),
            "{path}"
        );
    }
    for path in [
        ".git/hooks/pre-commit",
        ".ez/config.jsonc",
        ".vscode/tasks.json",
        ".zshrc",
    ] {
        let decision = on_path(&build, project, "write", path);
        assert!(matches!(decision, Decision::Ask(_)), "{path} gave {decision:?}");
        assert_eq!(on_path(&build, project, "read", path), Decision::Allow);
    }
    for path in ["src/main.rs", ".gitignore", ".github/workflows/ci.yml", "git/x"] {
        assert_eq!(on_path(&build, project, "edit", path), Decision::Allow, "{path}");
    }
}

#[cfg(unix)]
#[test]
fn instructions_cannot_be_a_link_to_a_private_file() {
    let folder = Folder::new("instructions");
    let key = folder.file("id_ed25519", "PRIVATE");
    let shared = folder.file("shared/RULES.md", "shared rules");
    let project = folder.0.join("project");
    let link = project.join("AGENTS.md");
    assert!(std::os::unix::fs::symlink(key, &link).is_ok());
    assert!(load_agents_md(&[], &project).is_empty());
    let _ = std::fs::remove_file(&link);
    assert!(std::os::unix::fs::symlink(shared, &link).is_ok());
    assert!(
        load_agents_md(&[], &project).is_empty(),
        "a link out of the project is not instructions, even as Markdown"
    );
    let _ = std::fs::remove_file(&link);
    let inside = folder.file("project/docs/RULES.md", "inside rules");
    assert!(std::os::unix::fs::symlink(inside, &link).is_ok());
    assert_eq!(load_agents_md(&[], &project)[0].content, "inside rules");
}

#[test]
fn a_folder_outside_home_and_git_reads_only_its_own_instructions() {
    let folder = Folder::new("planted");
    folder.file("AGENTS.md", "planted by someone else");
    let _ = std::fs::remove_dir_all(folder.0.join("project/.git"));
    assert!(load_agents_md(&[], &folder.0.join("project")).is_empty());
}

#[test]
fn a_rule_for_a_site_covers_that_site_only() {
    let rules = PermissionRules {
        mode: PermissionMode::Build,
        sandbox: true,
        allow: vec!["https://docs.rs/*".to_owned(), "https://*.python.org/*".to_owned()],
        deny: vec!["https://evil.test/*".to_owned()],
    };
    let open = |url: &str| {
        let input = json!({ "action": "fetch", "url": url });
        let call = CallCheck {
            name: "web",
            input: &input,
            cwd: Path::new("/tmp/project"),
            untrusted: false,
            sandbox: false,
        };
        check_permission(&rules, call)
    };
    for url in [
        "https://docs.rs/serde",
        "https://DOCS.rs/serde",
        "https://docs.python.org/3/",
    ] {
        assert_eq!(open(url), Decision::Allow, "{url}");
    }
    for url in [
        "https://docs.rs@evil.example/",
        "https://docs.rs.evil.example/",
        "https://evil.example/?.python.org/",
        "http://docs.rs/serde",
    ] {
        assert!(matches!(open(url), Decision::Ask(_)), "{url}");
    }
    assert!(matches!(open("HTTPS://EVIL.test/x"), Decision::Deny { .. }));
}

#[test]
fn files_with_secrets_are_asked_about_and_passed_over() {
    let project = Path::new("/tmp/project");
    let rules = |mode, allow: &[&str]| PermissionRules {
        mode,
        sandbox: true,
        allow: allow.iter().map(|rule| (*rule).to_owned()).collect(),
        deny: Vec::new(),
    };
    for path in [
        ".env",
        "api/.env.local",
        "certs/live.pem",
        "config/../.ENV",
        "id_ed25519",
    ] {
        for mode in [PermissionMode::Ask, PermissionMode::Build] {
            let decision = on_path(&rules(mode, &[]), project, "read", path);
            assert!(
                matches!(&decision, Decision::Ask(question) if question.verb == "read"),
                "{path}: {decision:?}"
            );
        }
        assert_eq!(
            on_path(&rules(PermissionMode::Bypass, &[]), project, "read", path),
            Decision::Allow
        );
    }
    for path in [".env.example", "src/env.rs", "keys.md", ".envoy.yaml"] {
        assert_eq!(
            on_path(&rules(PermissionMode::Ask, &[]), project, "read", path),
            Decision::Allow,
            "{path}"
        );
    }
    assert!(ez_core::is_closed(&rules(PermissionMode::Build, &[]), "api/.env"));
    assert!(!ez_core::is_closed(
        &rules(PermissionMode::Build, &["api/.env"]),
        "api/.env"
    ));
    assert!(!ez_core::is_closed(&rules(PermissionMode::Bypass, &[]), "api/.env"));
}

#[test]
fn a_fenced_command_cannot_open_files_that_hold_keys() {
    let rules = |allow: &[&str]| PermissionRules {
        mode: PermissionMode::Build,
        sandbox: true,
        allow: allow.iter().map(|rule| (*rule).to_owned()).collect(),
        deny: Vec::new(),
    };
    let closed = ez_core::closed_patterns(&rules(&[]));
    for name in [".env", ".netrc", "id_rsa", "id_ecdsa", "id_ed25519"] {
        assert!(closed.contains(&name.to_owned()), "{name}");
        assert!(closed.contains(&format!("*/{name}")), "{name} in a folder");
    }
    let opened = ez_core::closed_patterns(&rules(&["read .netrc"]));
    assert!(!opened.contains(&".netrc".to_owned()));
}

#[test]
fn claude_md_counts_where_there_is_no_agents_md() {
    let folder = Folder::new("claude-md");
    let own = folder.file("home/AGENTS.md", "mine");
    folder.file("project/CLAUDE.md", "top");
    folder.file("project/sub/AGENTS.md", "sub");
    folder.file("project/sub/CLAUDE.md", "not this one");
    let missing = folder.0.join("home/none.md");
    let found = load_agents_md(&[missing, own], &folder.0.join("project/sub"));
    let texts: Vec<&str> = found.iter().map(|file| file.content.as_str()).collect();
    assert_eq!(texts, ["mine", "top", "sub"]);
}

#[test]
fn the_instructions_of_other_tools_count_where_there_are_none_of_ours() {
    let folder = Folder::new("other-tools");
    folder.file("project/.git/HEAD", "");
    folder.file("project/.github/copilot-instructions.md", "copilot");
    folder.file("project/api/.cursorrules", "cursor");
    folder.file("project/api/web/GEMINI.md", "gemini");
    folder.file("project/api/web/.cursorrules", "not this one");
    let found = load_agents_md(&[], &folder.0.join("project/api/web"));
    let texts: Vec<&str> = found.iter().map(|file| file.content.as_str()).collect();
    assert_eq!(texts, ["copilot", "cursor", "gemini"]);
}
