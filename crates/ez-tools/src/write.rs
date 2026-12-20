//! The write tool: a whole text file, created or replaced inside the project.

use crate::project;
use crate::tool::{Context, Tool, text_result};
use ez_protocol::ToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

/// The arguments a model sends to `write`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct WriteInput {
    /// The file to write, relative to the project directory or inside it.
    path: String,
    /// Everything the file will hold.
    content: String,
}

/// Creates a text file or replaces all of it, with any directories it needs.
#[derive(Debug, Default, Clone, Copy)]
pub struct WriteTool;

impl Tool for WriteTool {
    fn name(&self) -> &'static str {
        "write"
    }

    fn description(&self) -> &'static str {
        "Create a text file in the project, or replace all of one. To change part of a file, use edit."
    }

    fn input_schema(&self) -> Value {
        schemars::schema_for!(WriteInput).to_value()
    }

    async fn run(&self, input: Value, ctx: &Context) -> ToolResult {
        text_result(write(input, ctx).await)
    }
}

async fn write(input: Value, ctx: &Context) -> Result<String, String> {
    let WriteInput { path, content } =
        serde_json::from_value(input).map_err(|error| format!("write takes {{ path, content }}: {error}"))?;
    let file = project::writable(ctx, &path).await?;
    let replaces = match tokio::fs::metadata(&file).await {
        Ok(metadata) if metadata.is_dir() => return Err(format!("{path} is a directory; name a file inside it")),
        Ok(_) => true,
        Err(_) => false,
    };
    project::check_cancelled(ctx)?;
    if let Some(parent) = file.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("cannot create the directory for {path}: {error}"))?;
    }
    tokio::fs::write(&file, &content)
        .await
        .map_err(|error| format!("cannot write {path}: {error}"))?;
    let verb = if replaces { "replaced" } else { "created" };
    let lines = match content.lines().count() {
        1 => "1 line".to_owned(),
        lines => format!("{lines} lines"),
    };
    Ok(format!("{verb} {path}, {lines}"))
}
