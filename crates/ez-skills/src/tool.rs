//! The skill tool: hands the model the instructions of one skill.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ez_protocol::ToolResult;
use ez_tools::{Context, Tool};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::find::Skill;
use crate::head;

/// How many links in a row are followed, as many as Linux follows itself.
const LINKS: usize = 40;

/// How many files of a skill are listed.
const FILES: usize = 50;
/// The largest file the tool opens, in bytes: the same as the read tool.
const MAX_BYTES: u64 = 10 * 1024 * 1024;
/// What a call returns when the user stopped the turn.
const CANCELLED: &str = "the call was cancelled";

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SkillInput {
    /// The skill's name, as the list has it.
    name: String,
    /// What the user wrote after the skill's name, if anything.
    arguments: Option<String>,
}

/// Opens skills for the model, leaving out those only the user may open.
#[derive(Debug, Clone, Default)]
pub struct SkillTool {
    skills: Arc<Vec<Skill>>,
}

impl SkillTool {
    /// A tool that opens these skills for the model.
    pub fn new(skills: Vec<Skill>) -> Self {
        Self {
            skills: Arc::new(skills.into_iter().filter(|skill| !skill.user_only).collect()),
        }
    }

    /// A tool that opens all of these skills, for a call the user made.
    pub fn for_user(skills: Vec<Skill>) -> Self {
        Self {
            skills: Arc::new(skills),
        }
    }

    /// The skills it opens.
    pub fn skills(&self) -> &[Skill] {
        &self.skills
    }

    async fn open(&self, input: Value, ctx: &Context) -> Result<String, String> {
        let SkillInput { name, arguments } =
            serde_json::from_value(input).map_err(|error| format!("skill takes {{ name, arguments? }}: {error}"))?;
        let Some(skill) = self.skills.iter().find(|skill| skill.name == name) else {
            let names: Vec<&str> = self.skills.iter().map(|skill| skill.name.as_str()).collect();
            return Err(format!("there is no skill {name}; there are: {}", names.join(", ")));
        };
        self.open_skill(skill, &name, arguments.unwrap_or_default(), ctx).await
    }

    async fn open_skill(&self, skill: &Skill, name: &str, arguments: String, ctx: &Context) -> Result<String, String> {
        let file = skill.command.clone().unwrap_or_else(|| skill.folder.join("SKILL.md"));
        let bytes = read_file(&file, ctx)
            .await
            .map_err(|error| format!("cannot read the skill {name}: {error}"))?;
        let text = String::from_utf8_lossy(&bytes);
        let body = head::split(&text)
            .map_or(text.as_ref(), |(_, body)| body)
            .trim()
            .to_owned();
        // Skills written for other tools mark the place for what the user wrote.
        let marked = body.contains("$ARGUMENTS");
        let mut text = body.replace("$ARGUMENTS", &arguments);
        if !marked && !arguments.trim().is_empty() {
            text.push_str(&format!("\n\nThe user added: {arguments}"));
        }
        let files = match skill.command {
            Some(_) => Vec::new(),
            None => files(&skill.folder, ctx).await,
        };
        let mut out = format!(
            "<skill name=\"{name}\" folder=\"{}\">\n{text}\n</skill>",
            skill.folder.display()
        );
        if !files.is_empty() {
            out.push_str(&format!(
                "\nFiles of this skill, below its folder. Read one when the text above points to it:\n{}",
                files.join("\n")
            ));
        }
        Ok(out)
    }
}

/// Reads the text of a skill off the runtime, refusing a closed or oversized file.
async fn read_file(path: &Path, ctx: &Context) -> Result<Vec<u8>, String> {
    if is_closed(path, ctx).await {
        return Err("it is closed by a rule".to_owned());
    }
    let meta = tokio::fs::metadata(path).await.map_err(|error| error.to_string())?;
    if meta.is_dir() {
        return Err("its SKILL.md is a directory".to_owned());
    }
    if meta.len() > MAX_BYTES {
        return Err(format!("it is {} bytes; ez stops at 10 MB", meta.len()));
    }
    tokio::fs::read(path).await.map_err(|error| error.to_string())
}

/// Whether a rule closes a file of the project, by the path it was found at or any place its links lead through.
async fn is_closed(path: &Path, ctx: &Context) -> bool {
    let project = tokio::fs::canonicalize(&ctx.cwd).await.ok();
    let roots = [Some(ctx.cwd.as_path()), project.as_deref()];
    places(path).await.iter().any(|path| {
        let mut inside = roots.iter().flatten().filter_map(|root| path.strip_prefix(root).ok());
        inside.any(|relative| {
            // Rules are written with slashes on every system.
            let parts: Vec<_> = relative.iter().map(|part| part.to_string_lossy()).collect();
            ctx.closed.contains(&parts.join("/"))
        })
    })
}

/// A path, and where it and each link after it really are.
async fn places(path: &Path) -> Vec<PathBuf> {
    let mut found = vec![path.to_path_buf()];
    let mut next = path.to_path_buf();
    for _ in 0..=LINKS {
        let (Some(folder), Some(name)) = (next.parent(), next.file_name()) else {
            break;
        };
        let Ok(folder) = tokio::fs::canonicalize(folder).await else {
            break;
        };
        let real = folder.join(name);
        let link = tokio::fs::read_link(&real).await;
        found.push(real);
        let Ok(target) = link else {
            break;
        };
        next = folder.join(target);
    }
    found
}

/// The files that come with a skill, from its folder.
async fn files(folder: &Path, ctx: &Context) -> Vec<String> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(dir) = open.pop() {
        let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            let Ok(kind) = entry.file_type().await else {
                continue;
            };
            if kind.is_dir() && !hidden {
                open.push(path);
            } else if kind.is_file() && !hidden {
                let name = path.strip_prefix(folder).unwrap_or(&path).display().to_string();
                if name != "SKILL.md" && !is_closed(&path, ctx).await {
                    found.push(name);
                }
            }
        }
    }
    found.sort();
    let more = found.len().saturating_sub(FILES);
    found.truncate(FILES);
    if more > 0 {
        found.push(format!("and {more} more"));
    }
    found
}

impl Tool for SkillTool {
    fn name(&self) -> &'static str {
        "skill"
    }

    fn description(&self) -> &'static str {
        "Open a skill: instructions for one job, written for this project or by the user."
    }

    fn input_schema(&self) -> Value {
        schemars::schema_for!(SkillInput).to_value()
    }

    fn parallel_safe(&self, _input: &Value) -> bool {
        true
    }

    async fn run(&self, input: Value, ctx: &Context) -> ToolResult {
        let result = tokio::select! {
            biased;
            () = ctx.cancel.cancelled() => Err(CANCELLED.to_owned()),
            result = self.open(input, ctx) => result,
        };
        match result {
            Ok(text) => ToolResult::Ok {
                output: Value::String(text),
            },
            Err(message) => ToolResult::Error { message },
        }
    }
}
