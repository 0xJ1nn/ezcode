//! Connects `ez-tools` implementations to `ez-core`'s `ToolExecutor` trait.

use std::path::PathBuf;

use ez_core::ToolExecutor;
use ez_models::ToolSpec;
use ez_protocol::ToolResult;
#[cfg(unix)]
use ez_tools::ShellTool;
use ez_tools::{Context, EditTool, GitTool, ReadTool, SearchTool, TodoTool, Tool, WebTool, WriteTool};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

/// Built-in tool suite exposed to every model turn.
#[derive(Debug, Default, Clone)]
pub struct BuiltinTools {
    web: WebTool,
}

impl ToolExecutor for BuiltinTools {
    fn specs(&self) -> Vec<ToolSpec> {
        let mut specs = vec![
            spec_for(&ReadTool),
            spec_for(&WriteTool),
            spec_for(&EditTool),
            spec_for(&SearchTool),
            spec_for(&GitTool),
            spec_for(&self.web),
            spec_for(&TodoTool),
        ];
        #[cfg(unix)]
        specs.push(spec_for(&ShellTool));
        specs
    }

    async fn execute(&self, name: &str, input: Value, cwd: PathBuf, cancel: CancellationToken) -> ToolResult {
        let ctx = Context { cwd, cancel };
        match name {
            "read" => ReadTool.run(input, &ctx).await,
            "write" => WriteTool.run(input, &ctx).await,
            "edit" => EditTool.run(input, &ctx).await,
            "search" => SearchTool.run(input, &ctx).await,
            "git" => GitTool.run(input, &ctx).await,
            "web" => self.web.run(input, &ctx).await,
            "todo" => TodoTool.run(input, &ctx).await,
            #[cfg(unix)]
            "shell" => ShellTool.run(input, &ctx).await,
            other => ToolResult::Error {
                message: format!("unknown tool `{other}`"),
            },
        }
    }
}

fn spec_for<T: Tool>(tool: &T) -> ToolSpec {
    ToolSpec {
        name: tool.name().to_owned(),
        description: tool.description().to_owned(),
        input_schema: tool.input_schema(),
    }
}
