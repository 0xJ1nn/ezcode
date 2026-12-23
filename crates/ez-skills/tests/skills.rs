//! Skills on disk, as a model and a user meet them.

use std::path::PathBuf;

use ez_protocol::ToolResult;
use ez_skills::{SkillTool, find_skills, list_for_model, skill_folders};
use ez_tools::{ClosedFiles, Context, Tool};
use serde_json::json;

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ez-skills-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        assert!(std::fs::create_dir_all(path.join("project/.git")).is_ok());
        Self(path.canonicalize().unwrap_or(path))
    }

    fn skill(&self, folder: &str, head: &str, body: &str) {
        let folder = self.0.join(folder);
        assert!(std::fs::create_dir_all(&folder).is_ok());
        assert!(std::fs::write(folder.join("SKILL.md"), format!("---\n{head}\n---\n{body}\n")).is_ok());
    }

    fn folders(&self) -> Vec<PathBuf> {
        let (home, config) = (self.0.join("user"), self.0.join("user/.config/ezcode"));
        skill_folders(&self.0.join("project/api"), Some(&home), Some(&config))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn skills_of_every_tool_are_found_and_the_nearest_counts() {
    let place = Place::new("find");
    assert!(std::fs::create_dir_all(place.0.join("project/api")).is_ok());
    place.skill(
        "project/api/.ez/skills/release",
        "name: release\ndescription: nearest",
        "a",
    );
    place.skill(
        "project/.claude/skills/release",
        "name: release\ndescription: project",
        "b",
    );
    place.skill("user/.agents/skills/release", "name: release\ndescription: user", "c");
    place.skill(
        "project/.agents/skills/web/a11y",
        "description: Check a page for everyone.",
        "d",
    );
    place.skill(
        "user/.config/ezcode/skills/tidy",
        "name: tidy\ndescription: Tidy up.",
        "e",
    );
    place.skill("project/.opencode/skills/tidy", "description: Project first.", "g");
    place.skill("project/.cursor/skills/ship", "description: From Cursor.", "h");
    place.skill("user/.config/opencode/skills/plan", "description: From opencode.", "i");
    place.skill("user/.cursor/skills/plan", "description: Later.", "j");
    place.skill("project/.ez/skills/broken", "name: broken", "no description");
    place.skill(
        "project/.ez/skills/odd",
        "name: ../../odd\ndescription: A name that is a path.",
        "f",
    );
    let found = find_skills(&place.folders());
    let named: Vec<(&str, &str)> = found
        .iter()
        .map(|skill| (skill.name.as_str(), skill.description.as_str()))
        .collect();
    let expected = [
        ("a11y", "Check a page for everyone."),
        ("plan", "From opencode."),
        ("release", "nearest"),
        ("ship", "From Cursor."),
        ("tidy", "Project first."),
    ];
    assert_eq!(named, expected);
}

#[test]
fn the_model_gets_names_and_not_the_ones_kept_from_it() {
    let place = Place::new("list");
    place.skill("project/.ez/skills/a", "name: a\ndescription: First.", "long body");
    place.skill(
        "project/.ez/skills/b",
        "name: b\ndescription: Second.\ndisable-model-invocation: true",
        "x",
    );
    let folders = skill_folders(&place.0.join("project"), None, None);
    let text = list_for_model(&find_skills(&folders));
    assert!(
        text.contains("\n- a: First.") && !text.contains("- b:") && !text.contains("long body"),
        "{text}"
    );
    assert_eq!(list_for_model(&[]), "");
}

#[test]
fn a_long_list_is_shortened_and_says_so() {
    let place = Place::new("long");
    let words = "word ".repeat(200);
    for at in 0..300 {
        let name = format!("skill-{at:03}");
        place.skill(
            &format!("project/.ez/skills/{name}"),
            &format!("name: {name}\ndescription: {words}"),
            "x",
        );
    }
    let folders = skill_folders(&place.0.join("project"), None, None);
    let text = list_for_model(&find_skills(&folders));
    assert!(text.chars().count() < 8_200, "{}", text.chars().count());
    assert!(text.contains("more, which the user can name"));
}

#[tokio::test]
async fn opening_a_skill_gives_its_text_its_files_and_what_the_user_added() {
    let place = Place::new("open");
    place.skill(
        "project/.ez/skills/release",
        "name: release\ndescription: Ship.",
        "Tag $ARGUMENTS, then read notes.md.",
    );
    assert!(std::fs::write(place.0.join("project/.ez/skills/release/notes.md"), "n").is_ok());
    let tool = SkillTool::new(find_skills(&skill_folders(&place.0.join("project"), None, None)));
    let ctx = Context {
        env: ez_tools::Environment::current(),
        cwd: place.0.clone(),
        cancel: tokio_util::sync::CancellationToken::new(),
        readable: Vec::new(),
        closed: ClosedFiles::default(),
        fence: None,
        sites: None,
    };
    let opened = tool.run(json!({ "name": "release", "arguments": "1.2" }), &ctx).await;
    let text = format!("{opened:?}");
    assert!(
        text.contains("Tag 1.2, then") && text.contains("notes.md") && !text.contains("description"),
        "{text}"
    );
    let missing = tool.run(json!({ "name": "deploy" }), &ctx).await;
    assert!(matches!(missing, ToolResult::Error { message } if message.contains("there are: release")));
}
