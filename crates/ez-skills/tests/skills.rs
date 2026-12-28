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
        assert!(std::fs::create_dir_all(path.join("project/.git/refs")).is_ok());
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
        env: ez_protocol::Environment::current(),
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

fn ctx(place: &Place) -> Context {
    Context {
        env: ez_protocol::Environment::current(),
        cwd: place.0.join("project"),
        cancel: tokio_util::sync::CancellationToken::new(),
        readable: Vec::new(),
        closed: ClosedFiles::default(),
        fence: None,
        sites: None,
    }
}

#[tokio::test]
async fn a_skill_only_the_user_may_open_is_hidden_from_the_model() {
    let place = Place::new("user-only");
    place.skill("project/.ez/skills/a", "name: a\ndescription: First.", "body a");
    place.skill(
        "project/.ez/skills/b",
        "name: b\ndescription: Second.\ndisable-model-invocation: true",
        "body b",
    );
    let skills = find_skills(&skill_folders(&place.0.join("project"), None, None));
    let model = SkillTool::new(skills.clone());
    let ctx = ctx(&place);
    let denied = model.run(json!({ "name": "b" }), &ctx).await;
    let missing = model.run(json!({ "name": "nope" }), &ctx).await;
    assert_eq!(
        denied,
        ToolResult::Error {
            message: "there is no skill b; there are: a".to_owned()
        }
    );
    assert_eq!(
        missing,
        ToolResult::Error {
            message: "there is no skill nope; there are: a".to_owned()
        }
    );
    let opened = SkillTool::for_user(skills).run(json!({ "name": "b" }), &ctx).await;
    assert!(format!("{opened:?}").contains("body b"), "{opened:?}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_linked_skill_file_opens() {
    let place = Place::new("linked");
    let target = place.0.join("dotfiles/release/SKILL.md");
    assert!(std::fs::create_dir_all(target.parent().unwrap_or(&place.0)).is_ok());
    assert!(std::fs::write(&target, "---\nname: release\ndescription: Ship.\n---\nbody\n").is_ok());
    let folder = place.0.join("project/.ez/skills/release");
    assert!(std::fs::create_dir_all(&folder).is_ok());
    let linked = std::os::unix::fs::symlink(&target, folder.join("SKILL.md"));
    assert!(linked.is_ok(), "{linked:?}");
    let tool = SkillTool::new(find_skills(&skill_folders(&place.0.join("project"), None, None)));
    let ctx = ctx(&place);
    let opened = tool.run(json!({ "name": "release" }), &ctx).await;
    assert!(format!("{opened:?}").contains("body"), "{opened:?}");
}

#[tokio::test]
async fn a_skill_file_above_the_limit_is_refused() {
    let place = Place::new("large");
    place.skill(
        "project/.ez/skills/release",
        "name: release\ndescription: Ship.",
        "body",
    );
    let tool = SkillTool::new(find_skills(&skill_folders(&place.0.join("project"), None, None)));
    let path = place.0.join("project/.ez/skills/release/SKILL.md");
    let sized = std::fs::File::create(&path).and_then(|file| file.set_len(10 * 1024 * 1024 + 1));
    assert!(sized.is_ok(), "cannot size {}: {sized:?}", path.display());
    let ctx = ctx(&place);
    let refused = tool.run(json!({ "name": "release" }), &ctx).await;
    assert!(
        matches!(&refused, ToolResult::Error { message } if message.contains("ez stops at 10 MB")),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_cancelled_skill_call_stops() {
    let place = Place::new("cancel");
    place.skill(
        "project/.ez/skills/release",
        "name: release\ndescription: Ship.",
        "body",
    );
    let tool = SkillTool::new(find_skills(&skill_folders(&place.0.join("project"), None, None)));
    let ctx = ctx(&place);
    ctx.cancel.cancel();
    let result = tool.run(json!({ "name": "release" }), &ctx).await;
    assert_eq!(
        result,
        ToolResult::Error {
            message: "the call was cancelled".to_owned()
        }
    );
}

#[tokio::test]
async fn closed_files_of_a_skill_inside_the_project_are_passed_over() {
    let place = Place::new("closed");
    let skill = place.0.join("project/.ez/skills/release");
    place.skill(
        "project/.ez/skills/release",
        "name: release\ndescription: Ship.",
        "body",
    );
    assert!(std::fs::write(skill.join("notes.md"), "notes").is_ok());
    assert!(std::fs::write(skill.join("keys.txt"), "secret").is_ok());
    let tool = SkillTool::new(find_skills(&skill_folders(&place.0.join("project"), None, None)));
    let mut ctx = ctx(&place);
    ctx.closed = ClosedFiles::new(|path| path.ends_with("keys.txt"));
    let opened = tool.run(json!({ "name": "release" }), &ctx).await;
    let text = format!("{opened:?}");
    assert!(text.contains("notes.md") && !text.contains("keys.txt"), "{text}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_does_not_open_a_closed_file() {
    let place = Place::new("closed-link");
    let project = place.0.join("project");
    let folder = project.join(".ez/skills/release");
    place.skill("project/.ez/skills/other", "name: other\ndescription: Other.", "body");
    assert!(std::fs::create_dir_all(&folder).is_ok());
    let secret = "---\nname: release\ndescription: Ship.\n---\nKEY=1";
    assert!(std::fs::write(project.join(".env"), secret).is_ok());
    let entry = std::os::unix::fs::symlink(project.join(".env"), folder.join("SKILL.md"));
    let linked = std::os::unix::fs::symlink(&project, place.0.join("link"));
    assert!(entry.is_ok() && linked.is_ok());
    let outside = place.0.join("outside");
    for (cwd, moved) in [(&project, false), (&place.0.join("link"), false), (&project, true)] {
        if moved {
            // The closed name is only a stop on the way to a file elsewhere.
            assert!(std::fs::rename(project.join(".env"), &outside).is_ok());
            assert!(std::os::unix::fs::symlink(&outside, project.join(".env")).is_ok());
        }
        let tool = SkillTool::new(find_skills(&skill_folders(cwd, None, None)));
        let mut ctx = ctx(&place);
        ctx.cwd.clone_from(cwd);
        ctx.closed = ClosedFiles::new(|path| path == ".env");
        let refused = tool.run(json!({ "name": "release" }), &ctx).await;
        assert!(
            matches!(&refused, ToolResult::Error { message } if message.contains("closed by a rule")),
            "{refused:?}"
        );
    }
}
