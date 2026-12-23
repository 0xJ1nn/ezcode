//! The skill tool: hands the model the instructions of one skill.

use std::path::Path;
use std::sync::Arc;

use ez_protocol::ToolResult;
use ez_tools::{Context, Tool};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::find::Skill;

/// How many files of a skill are named.
const FILES: usize = 50;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SkillInput {
    /// The skill's name, as the list has it.
    name: String,
    /// What the user wrote after the skill's name, if anything.
    arguments: Option<String>,
}

/// Opens skills for the model.
#[derive(Debug, Clone, Default)]
pub struct SkillTool {
    skills: Arc<Vec<Skill>>,
}

impl SkillTool {
    /// A tool that opens these skills.
    pub fn new(skills: Vec<Skill>) -> Self {
        Self {
            skills: Arc::new(skills),
        }
    }

    /// The skills it opens.
    pub fn skills(&self) -> &[Skill] {
        &self.skills
    }

    fn open(&self, input: Value) -> Result<String, String> {
        let SkillInput { name, arguments } =
            serde_json::from_value(input).map_err(|error| format!("skill takes {{ name, arguments? }}: {error}"))?;
        let Some(skill) = self.skills.iter().find(|skill| skill.name == name) else {
            let names: Vec<&str> = self.skills.iter().map(|skill| skill.name.as_str()).collect();
            return Err(format!("there is no skill {name}; there are: {}", names.join(", ")));
        };
        let body = skill
            .body()
            .map_err(|error| format!("cannot read the skill {name}: {error}"))?;
        // Skills written for other tools mark the place for what the user wrote.
        let arguments = arguments.unwrap_or_default();
        let marked = body.contains("$ARGUMENTS");
        let mut text = body.replace("$ARGUMENTS", &arguments);
        if !marked && !arguments.trim().is_empty() {
            text.push_str(&format!("\n\nThe user added: {arguments}"));
        }
        let files = files(&skill.folder);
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

/// The files that come with a skill, from its folder.
fn files(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(dir) = open.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && !hidden => open.push(path),
                Ok(kind) if kind.is_file() && !hidden => {
                    let name = path.strip_prefix(folder).unwrap_or(&path).display().to_string();
                    if name != "SKILL.md" {
                        found.push(name);
                    }
                }
                _ => {}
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

    async fn run(&self, input: Value, _ctx: &Context) -> ToolResult {
        match self.open(input) {
            Ok(text) => ToolResult::Ok {
                output: Value::String(text),
            },
            Err(message) => ToolResult::Error { message },
        }
    }
}
