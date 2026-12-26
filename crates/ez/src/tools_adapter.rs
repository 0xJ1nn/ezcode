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
    all_skills: Vec<Skill>,
    skill: SkillTool,
    user_skill: SkillTool,
}

impl BuiltinTools {
    /// The tools of a session with these skills, whose commands start with these variables.
    pub fn new(skills: Vec<Skill>, env: Environment) -> Self {
        Self {
            env,
            web: WebTool::default(),
            user_skill: SkillTool::for_user(skills.clone()),
            skill: SkillTool::new(skills.clone()),
            all_skills: skills,
        }
    }

    /// The skills a session can open.
    pub fn skills(&self) -> &[Skill] {
        &self.all_skills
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
        // Also with skills only the user may open: the conversation then holds calls of this tool.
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
            from_user,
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
            "skill" => {
                if from_user {
                    self.user_skill.run(input, &ctx).await
                } else {
                    self.skill.run(input, &ctx).await
                }
            }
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

#[cfg(test)]
mod tests {
    use super::BuiltinTools;
    use ez_core::{CallPlace, PermissionRules, SiteDesk, ToolExecutor};
    use ez_protocol::ToolResult;
    use ez_skills::Skill;
    use ez_tools::Environment;
    use serde_json::json;

    fn place(from_user: bool) -> CallPlace {
        CallPlace {
            cwd: std::env::temp_dir(),
            cancel: tokio_util::sync::CancellationToken::new(),
            rules: PermissionRules::default(),
            fenced: false,
            sites: SiteDesk::closed(),
            from_user,
        }
    }

    #[tokio::test]
    async fn a_user_skill_opens_for_the_user_and_not_for_the_model() {
        let nowhere = std::env::temp_dir().join(format!("ez-no-skill-{}", std::process::id()));
        let skills = [
            Skill {
                name: "a".to_owned(),
                description: "First.".to_owned(),
                folder: nowhere.clone(),
                user_only: false,
            },
            Skill {
                name: "b".to_owned(),
                description: "Second.".to_owned(),
                folder: nowhere.clone(),
                user_only: true,
            },
        ];
        let tools = BuiltinTools::new(skills.to_vec(), Environment::current());
        assert_eq!(tools.skills().len(), 2);
        assert!(tools.specs().iter().any(|spec| spec.name == "skill"));
        let model = tools.execute("skill", json!({ "name": "b" }), place(false)).await;
        let missing = tools.execute("skill", json!({ "name": "nope" }), place(false)).await;
        assert_eq!(
            model,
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
        assert!(matches!(
            tools.execute("skill", json!({ "name": "b" }), place(true)).await,
            ToolResult::Error { message } if message.contains("cannot read the skill b")
        ));
    }
}
