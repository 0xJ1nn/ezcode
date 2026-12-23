//! `ez import` as a user runs it, with a project and a home folder of its own.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ez-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        assert!(std::fs::create_dir_all(path.join("project/.git")).is_ok());
        let place = Self(path.canonicalize().unwrap_or(path));
        place.file(
            "project/.claude/commands/front/new page.md",
            "---\ndescription: \"Don't guess: ask\"\nmodel: haiku\n---\nMake the page $ARGUMENTS.",
        );
        place.file("project/.cursor/commands/commit.md", "Commit it all.");
        place.file("project/.mcp.json", "{}");
        place.file("home/.codex/prompts/review.md", "# Review the diff\n\nBe strict.");
        place.file("home/.config/opencode/commands/review.md", "Another review.");
        place
    }

    fn file(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        assert!(
            path.parent()
                .is_some_and(|folder| std::fs::create_dir_all(folder).is_ok())
        );
        assert!(std::fs::write(path, text).is_ok());
    }

    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.0.join(path)).ok()
    }

    fn import(&self, flags: &[&str]) -> Output {
        let run = Command::new(env!("CARGO_BIN_EXE_ez"))
            .arg("import")
            .args(flags)
            .current_dir(self.0.join("project"))
            .env("HOME", self.0.join("home"))
            .env_remove("XDG_CONFIG_HOME")
            .stdin(Stdio::null())
            .output();
        assert!(run.is_ok(), "{run:?}");
        run.unwrap_or_else(|error| unreachable!("{error}"))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const PAGE: &str = "project/.ez/skills/front-new-page/SKILL.md";
const REVIEW: &str = "home/.config/ezcode/skills/review/SKILL.md";

#[test]
fn commands_become_skills_that_only_the_user_starts() {
    let place = Place::new("skills");
    let done = place.import(&["--yes"]);
    let text = String::from_utf8_lossy(&done.stdout);
    assert!(
        done.status.success() && text.ends_with("2 commands imported. In ez, type / to see them.\n"),
        "{text}"
    );
    let page = "---\nname: front-new-page\ndescription: 'Don''t guess: ask'\ndisable-model-invocation: true\n---\n\nMake the page $ARGUMENTS.\n";
    assert_eq!(place.read(PAGE).as_deref(), Some(page));
    let review = place.read(REVIEW).unwrap_or_default();
    assert!(
        review.contains("description: 'Review the diff'") && review.contains("Be strict."),
        "{review}"
    );
    assert_eq!(
        place.read("home/.codex/prompts/review.md").as_deref(),
        Some("# Review the diff\n\nBe strict.")
    );
}

#[test]
fn the_list_says_what_stays_and_a_second_run_changes_nothing() {
    let place = Place::new("again");
    let first = String::from_utf8_lossy(&place.import(&["--yes"]).stdout).into_owned();
    for line in [
        "/front-new-page  (Claude Code, .claude/commands/front/new page.md)\n      to .ez/skills/front-new-page\n",
        "/commit  ez has a command with this name",
        "/review  there is a skill with this name",
        "MCP servers  .mcp.json",
    ] {
        assert!(first.contains(line), "{line} is missing in {first}");
    }
    place.file(PAGE, "changed by the user");
    let second = place.import(&["--yes"]);
    let text = String::from_utf8_lossy(&second.stdout).into_owned();
    assert!(
        second.status.success() && text.starts_with("There are no commands to import"),
        "{text}"
    );
    assert_eq!(place.read(PAGE).as_deref(), Some("changed by the user"));
}

#[test]
fn nothing_is_written_without_a_yes() {
    let place = Place::new("ask");
    assert!(place.import(&["--dry-run", "--yes"]).status.success());
    let unasked = place.import(&[]);
    assert_eq!(unasked.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&unasked.stderr).contains("add --yes"));
    assert!(place.read(PAGE).is_none() && place.read(REVIEW).is_none());
}
