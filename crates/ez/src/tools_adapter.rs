//! Connects `ez-tools` implementations to `ez-core`'s `ToolExecutor` trait.

use std::path::PathBuf;
use std::sync::Arc;

use ez_core::{CallPlace, ToolExecutor, closed_patterns, is_closed};
use ez_models::ToolSpec;
use ez_protocol::ToolResult;
use ez_sandbox::{Fence, temporary_folders};
use ez_skills::{Skill, SkillTool};
#[cfg(unix)]
use ez_tools::ShellTool;
use ez_tools::{
    ClosedFiles, Context, EditTool, Environment, GitTool, ReadTool, SearchTool, Sites, TodoTool, Tool, WebTool,
    WriteTool,
};
use serde_json::Value;

/// Built-in tool suite exposed to every model turn.
#[derive(Debug, Default, Clone)]
pub struct BuiltinTools {
    env: Environment,
    web: WebTool,
    skill: SkillTool,
}

impl BuiltinTools {
    /// The tools of a session with these skills, whose commands start with these variables.
    pub fn new(skills: Vec<Skill>, env: Environment) -> Self {
        Self {
            env,
            web: WebTool::default(),
            skill: SkillTool::new(skills),
        }
    }

    /// The skills a session can open.
    pub fn skills(&self) -> &[Skill] {
        self.skill.skills()
    }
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
        // A tool that opens nothing would only cost tokens.
        if !self.skills().is_empty() {
            specs.push(spec_for(&self.skill));
        }
        specs
    }

    async fn execute(&self, name: &str, input: Value, place: CallPlace) -> ToolResult {
        let CallPlace {
            cwd,
            cancel,
            rules,
            fenced,
            sites,
        } = place;
        let readable: Vec<PathBuf> = self.skills().iter().map(|skill| skill.folder.clone()).collect();
        let fence = fenced.then(|| {
            let closed = closed_patterns(&rules);
            Fence {
                root: cwd.clone(),
                home: std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default(),
                readable: readable.clone(),
                temporary: temporary_folders(),
                secrets: closed.secrets,
                copies: closed.copies,
                allowed: closed.allowed,
                denied: closed.denied,
                proxy: None,
            }
        });
        let closed = ClosedFiles::new(move |path| is_closed(&rules, path));
        let ctx = Context {
            cwd,
            cancel,
            env: self.env.clone(),
            readable,
            closed,
            fence,
            sites: Some(Sites::new(Arc::new(move |site| {
                let sites = sites.clone();
                Box::pin(async move { sites.ask(site).await })
            }))),
        };
        match name {
            "read" => ReadTool.run(input, &ctx).await,
            "write" => WriteTool.run(input, &ctx).await,
            "edit" => EditTool.run(input, &ctx).await,
            "search" => SearchTool.run(input, &ctx).await,
            "git" => GitTool.run(input, &ctx).await,
            "web" => self.web.run(input, &ctx).await,
            "todo" => TodoTool.run(input, &ctx).await,
            "skill" => self.skill.run(input, &ctx).await,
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
