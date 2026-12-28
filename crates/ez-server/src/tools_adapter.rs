//! The tools of a session, ours and those from outside, behind `ez-core`'s `ToolExecutor` trait.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ez_core::{CallPlace, ToolExecutor, closed_patterns, is_built_in, is_closed};
use ez_models::ToolSpec;
use ez_protocol::{Environment, PermissionRules, ToolResult, WebSearch};
use ez_sandbox::{Fence, temporary_folders};
use ez_skills::{Skill, SkillTool};
use ez_tools::ShellTool;
use ez_tools::{
    ClosedFiles, Context, EditTool, GitTool, OutsideTools, ReadTool, SearchTool, Sites, TodoTool, Tool, WebTool,
    WriteTool,
};
use serde_json::Value;

/// Every tool a model can call in a session.
#[derive(Debug, Default, Clone)]
pub struct BuiltinTools {
    env: Environment,
    web: WebTool,
    all_skills: Vec<Skill>,
    skill: SkillTool,
    user_skill: SkillTool,
    outside: OutsideTools,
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
            outside: OutsideTools::default(),
        }
    }

    /// Searches the web with this service.
    pub fn with_search(mut self, search: WebSearch) -> Self {
        self.web = WebTool::new(search, &self.env);
        self
    }

    /// Adds what others bring.
    pub fn with_outside(mut self, outside: OutsideTools) -> Self {
        self.outside = outside;
        self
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
            spec_for(&ShellTool),
        ];
        // Also with skills only the user may open: the conversation then holds calls of this tool.
        if !self.skills().is_empty() {
            specs.push(spec_for(&self.skill));
        }
        specs.extend(self.outside.iter().map(|(name, tool)| ToolSpec {
            name: name.to_owned(),
            description: tool.description().to_owned(),
            input_schema: tool.input_schema(),
        }));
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
        if !is_built_in(name) {
            let result = self.outside.run(name, input, cancel).await;
            return result.unwrap_or_else(|| ToolResult::Error {
                message: format!("unknown tool `{name}`"),
            });
        }
        let readable: Vec<PathBuf> = self.skills().iter().map(|skill| skill.folder.clone()).collect();
        let fence = fenced.then(|| fence(&cwd, &rules, readable.clone()));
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
            "shell" => ShellTool.run(input, &ctx).await,
            other => ToolResult::Error {
                message: format!("unknown tool `{other}`"),
            },
        }
    }
}

/// The sandbox of a folder, without the network.
pub(crate) fn fence(folder: &Path, rules: &PermissionRules, readable: Vec<PathBuf>) -> Fence {
    let closed = closed_patterns(rules);
    Fence {
        root: folder.to_path_buf(),
        home: ez_protocol::home::home().unwrap_or_default(),
        readable,
        temporary: temporary_folders(),
        secrets: closed.secrets,
        copies: closed.copies,
        allowed: closed.allowed,
        denied: closed.denied,
        proxy: None,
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
    use std::pin::Pin;
    use std::sync::Arc;

    use super::BuiltinTools;
    use ez_core::{CallPlace, SiteDesk, ToolExecutor, is_built_in};
    use ez_protocol::{Environment, PermissionRules, ToolResult};
    use ez_skills::Skill;
    use ez_tools::{OutsideTool, OutsideTools};
    use serde_json::{Value, json};
    use tokio_util::sync::CancellationToken;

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
                command: None,
                user_only: false,
            },
            Skill {
                name: "b".to_owned(),
                description: "Second.".to_owned(),
                folder: nowhere.clone(),
                command: None,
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

    struct Echo;

    impl OutsideTool for Echo {
        fn server(&self) -> &str {
            "lab"
        }

        fn name(&self) -> &str {
            "echo"
        }

        fn description(&self) -> &str {
            "Says it again."
        }

        fn input_schema(&self) -> Value {
            json!({ "type": "object" })
        }

        fn run(&self, input: Value, _: CancellationToken) -> Pin<Box<dyn Future<Output = ToolResult> + Send + '_>> {
            Box::pin(std::future::ready(ToolResult::Ok { output: input }))
        }
    }

    #[tokio::test]
    async fn an_outside_tool_is_offered_and_runs_beside_ours() {
        let mut outside = OutsideTools::default();
        assert!(outside.add(Arc::new(Echo)).is_ok());
        let tools = BuiltinTools::new(Vec::new(), Environment::default()).with_outside(outside);
        let names: Vec<String> = tools.specs().into_iter().map(|spec| spec.name).collect();
        assert!(names.contains(&"lab__echo".to_owned()) && names.contains(&"read".to_owned()));
        let said = tools.execute("lab__echo", json!({ "a": 1 }), place(false)).await;
        assert_eq!(
            said,
            ToolResult::Ok {
                output: json!({ "a": 1 })
            }
        );
        let gone = tools.execute("lab__gone", json!({}), place(false)).await;
        assert!(matches!(gone, ToolResult::Error { message } if message == "unknown tool `lab__gone`"));
    }

    #[test]
    fn the_rules_know_every_tool_of_ours() {
        let skill = Skill {
            name: "a".to_owned(),
            description: "First.".to_owned(),
            folder: std::env::temp_dir(),
            command: None,
            user_only: false,
        };
        let tools = BuiltinTools::new(vec![skill], Environment::default());
        for spec in tools.specs() {
            assert!(is_built_in(&spec.name), "{}", spec.name);
        }
    }
}
