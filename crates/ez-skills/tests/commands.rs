//! Commands of the user's own, from finding them to opening one.

use std::path::{Path, PathBuf};

use ez_protocol::ToolResult;
use ez_skills::{SkillTool, find_all, list_for_model};
use ez_tools::{ClosedFiles, Context, Tool};
use serde_json::json;

type Outcome = Result<(), Box<dyn std::error::Error>>;

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("ez-commands-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("project/.git/refs"))?;
        Ok(Self(path.canonicalize()?))
    }

    fn write(&self, file: &str, text: &str) -> std::io::Result<()> {
        let file = self.0.join(file);
        std::fs::create_dir_all(file.parent().unwrap_or(Path::new("")))?;
        std::fs::write(file, text)
    }

    fn all(&self) -> Vec<ez_skills::Skill> {
        let (home, config) = (self.0.join("user"), self.0.join("user/.config/ezcode"));
        find_all(&self.0.join("project/api"), Some(&home), Some(&config))
    }

    async fn open(&self, name: &str, arguments: &str, ctx: &Context) -> ToolResult {
        let input = json!({ "name": name, "arguments": arguments });
        SkillTool::for_user(self.all()).run(input, ctx).await
    }

    fn context(&self) -> Context {
        Context {
            env: ez_protocol::Environment::default(),
            cwd: self.0.join("project"),
            cancel: tokio_util::sync::CancellationToken::new(),
            readable: Vec::new(),
            closed: ClosedFiles::default(),
            fence: None,
            sites: None,
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn commands_are_found_and_the_nearest_counts() -> Outcome {
    let place = Place::new("find")?;
    place.write("project/api/.ez/commands/review.md", "# Review the API\nLook at it.")?;
    place.write("project/.ez/commands/review.md", "Review all")?;
    place.write(
        "project/.ez/commands/front/new page.md",
        "---\ndescription: Add a page\n---\nDo it.",
    )?;
    place.write("project/.ez/commands/empty.md", "\n")?;
    place.write("project/.ez/commands/notes.txt", "Not a command")?;
    place.write("project/.ez/commands/ship.md", "A command")?;
    place.write(
        "project/.claude/skills/ship/SKILL.md",
        "---\ndescription: A skill\n---\n",
    )?;
    place.write("user/.config/ezcode/commands/tidy.md", "Tidy up")?;
    let found = place.all();
    let named: Vec<_> = found
        .iter()
        .map(|skill| (skill.name.as_str(), skill.description.as_str(), skill.user_only))
        .collect();
    let expected = [
        ("front-new-page", "Add a page", true),
        ("review", "Review the API", true),
        ("ship", "A skill", false),
        ("tidy", "Tidy up", true),
    ];
    assert_eq!(named, expected);
    assert!(!list_for_model(&found).contains("tidy"));
    Ok(())
}

#[tokio::test]
async fn a_command_opens_with_what_the_user_wrote() -> Outcome {
    let place = Place::new("open")?;
    place.write(
        "project/.ez/commands/fix.md",
        "---\ndescription: Fix\n---\nFix issue $ARGUMENTS now.",
    )?;
    place.write("project/.ez/commands/other.md", "Other")?;
    let ToolResult::Ok { output } = place.open("fix", "12", &place.context()).await else {
        return Err("the command did not open".into());
    };
    let text = output.as_str().unwrap_or_default();
    assert!(text.contains("Fix issue 12 now."), "{text}");
    assert!(!text.contains("other.md"), "{text}");
    Ok(())
}

#[tokio::test]
async fn a_closed_command_does_not_open() -> Outcome {
    let place = Place::new("closed")?;
    place.write("project/.ez/commands/fix.md", "Fix it")?;
    let ctx = Context {
        closed: ClosedFiles::new(|path: &str| path == ".ez/commands/fix.md"),
        ..place.context()
    };
    let refused = place.open("fix", "", &ctx).await;
    assert!(
        matches!(&refused, ToolResult::Error { message } if message.contains("closed by a rule")),
        "{refused:?}"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_project_is_no_command() -> Outcome {
    let place = Place::new("link")?;
    place.write("elsewhere/private.md", "Private")?;
    place.write("project/.ez/commands/keys.txt", "Keys")?;
    let commands = place.0.join("project/.ez/commands");
    std::os::unix::fs::symlink(place.0.join("elsewhere/private.md"), commands.join("private.md"))?;
    std::os::unix::fs::symlink(place.0.join("elsewhere"), commands.join("more"))?;
    std::os::unix::fs::symlink(commands.join("keys.txt"), commands.join("keys.md"))?;
    assert_eq!(place.all(), []);
    Ok(())
}
