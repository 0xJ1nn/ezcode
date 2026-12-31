//! The tools of a session, ours and those from outside, behind `ez-core`'s `ToolExecutor` trait.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ez_core::{CallPlace, ToolExecutor, closed_patterns, is_built_in, is_closed};
use ez_models::{Limits, ToolSpec};
use ez_protocol::{Environment, PermissionRules, ToolResult, WebSearch};
use ez_sandbox::{Fence, temporary_folders};
use ez_skills::{Skill, SkillTool};
use ez_tools::ShellTool;
use ez_tools::find_tools::{
    FIND_TOOLS, USE_TOOL, find_description, find_schema, find_tools, use_description, use_schema,
};
use ez_tools::{
    ClosedFiles, Context, EditTool, GitTool, JobStore, JobsTool, OutsideTool, OutsideTools, PlanTool, ReadTool,
    SearchTool, Sites, TodoTool, Tool, WebTool, WriteTool,
};
use serde_json::Value;

/// Every tool a model can call in a session.
#[derive(Debug, Default, Clone)]
pub struct BuiltinTools {
    env: Environment,
    web: WebTool,
    jobs: JobStore,
    all_skills: Vec<Skill>,
    skill: SkillTool,
    user_skill: SkillTool,
    outside: OutsideTools,
    share: Option<u32>,
}

impl BuiltinTools {
    /// The tools of a session with these skills, whose commands start with these variables.
    pub fn new(skills: Vec<Skill>, env: Environment) -> Self {
        Self {
            env,
            web: WebTool::default(),
            jobs: JobStore::default(),
            user_skill: SkillTool::for_user(skills.clone()),
            skill: SkillTool::new(skills.clone()),
            all_skills: skills,
            outside: OutsideTools::default(),
            share: None,
        }
    }

    /// Searches the web with this service.
    pub fn with_search(mut self, search: WebSearch) -> Self {
        self.web = WebTool::new(search, &self.env);
        self
    }

    /// Adds what others bring. Past `share` percent of the model's context window, a request has only the names.
    pub fn with_outside(mut self, outside: OutsideTools, share: Option<u32>) -> Self {
        self.outside = outside;
        self.share = share;
        self
    }

    /// Whether the definitions of the outside tools take more of a request than the user wants.
    fn looks_up(&self, limits: &Limits) -> bool {
        let size = |(name, tool): (&str, &dyn OutsideTool)| {
            name.len() + tool.description().len() + tool.input_schema().to_string().len()
        };
        let Some(share) = self.share else {
            return false;
        };
        let bytes: usize = self.outside.iter().map(size).sum();
        if share == 0 {
            return bytes > 0;
        }
        // Four bytes to a token is the usual rule of thumb. Without a known window there is nothing to go by.
        let tokens = bytes.div_ceil(4) as u64;
        limits
            .context_window
            .is_some_and(|window| tokens.saturating_mul(100) > window.saturating_mul(share.into()))
    }

    fn own_specs(&self) -> Vec<ToolSpec> {
        let mut specs = vec![
            spec_for(&ReadTool),
            spec_for(&WriteTool),
            spec_for(&EditTool),
            spec_for(&SearchTool),
            spec_for(&GitTool),
            spec_for(&self.web),
            spec_for(&TodoTool),
            spec_for(&PlanTool),
            spec_for(&ShellTool),
            spec_for(&JobsTool::new(self.jobs.clone())),
        ];
        // Also with skills only the user may open: the conversation then holds calls of this tool.
        if !self.skills().is_empty() {
            specs.push(spec_for(&self.skill));
        }
        specs
    }

    /// The skills a session can open.
    pub fn skills(&self) -> &[Skill] {
        &self.all_skills
    }

    /// Stops all non-persistent background shell jobs started in this session.
    pub fn stop_ephemeral_jobs(&self) {
        self.jobs.stop_ephemeral();
    }
}

impl ToolExecutor for BuiltinTools {
    fn specs(&self) -> Vec<ToolSpec> {
        let mut specs = self.own_specs();
        specs.extend(self.outside.iter().map(|(name, tool)| ToolSpec {
            name: name.to_owned(),
            description: tool.description().to_owned(),
            input_schema: tool.input_schema(),
        }));
        specs
    }

    fn offered(&self, limits: &Limits) -> Vec<ToolSpec> {
        if !self.looks_up(limits) {
            return self.specs();
        }
        let mut specs = self.own_specs();
        specs.push(ToolSpec {
            name: FIND_TOOLS.to_owned(),
            description: find_description(&self.outside),
            input_schema: find_schema(),
        });
        specs.push(ToolSpec {
            name: USE_TOOL.to_owned(),
            description: use_description(),
            input_schema: use_schema(),
        });
        specs
    }

    fn is_parallel_safe(&self, name: &str, input: &Value) -> bool {
        if !is_built_in(name) {
            return self.outside.is_parallel_safe(name);
        }
        match name {
            "read" => ReadTool.parallel_safe(input),
            "search" => SearchTool.parallel_safe(input),
            "git" => GitTool.parallel_safe(input),
            "jobs" => JobsTool::parallel_safe_input(input),
            "skill" => self.skill.parallel_safe(input),
            FIND_TOOLS => true,
            _ => false,
        }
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
            "plan" => PlanTool.run(input, &ctx).await,
            "skill" => {
                if from_user {
                    self.user_skill.run(input, &ctx).await
                } else {
                    self.skill.run(input, &ctx).await
                }
            }
            "shell" => ShellTool.run_with_jobs(input, &ctx, &self.jobs).await,
            "jobs" => JobsTool::new(self.jobs.clone()).run(input, &ctx).await,
            FIND_TOOLS => find_tools(&self.outside, &input),
            USE_TOOL => ToolResult::Error {
                message: "give the `name` of a tool and its `arguments` as a JSON object".to_owned(),
            },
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

    use super::{BuiltinTools, FIND_TOOLS, USE_TOOL};
    use ez_core::{CallPlace, SiteDesk, ToolExecutor, is_built_in};
    use ez_models::Limits;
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
        let tools = BuiltinTools::new(Vec::new(), Environment::default()).with_outside(outside, Some(5));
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

    #[tokio::test]
    async fn definitions_that_take_too_much_room_are_looked_up() {
        let mut outside = OutsideTools::default();
        assert!(outside.add(Arc::new(Echo)).is_ok());
        let offered = |share, context_window| {
            let limits = Limits {
                context_window,
                ..Limits::default()
            };
            let tools = BuiltinTools::new(Vec::new(), Environment::default()).with_outside(outside.clone(), share);
            let names: Vec<String> = tools.offered(&limits).into_iter().map(|spec| spec.name).collect();
            (
                names.contains(&"lab__echo".to_owned()),
                names.contains(&"use_tool".to_owned()),
            )
        };
        let (sent, looked_up) = ((true, false), (false, true));
        // The definition is about ten tokens.
        assert_eq!(offered(Some(5), Some(100_000)), sent);
        assert_eq!(offered(Some(5), Some(100)), looked_up);
        assert_eq!(offered(Some(50), Some(100)), sent);
        assert_eq!(offered(Some(5), None), sent);
        assert_eq!(offered(Some(0), None), looked_up);
        assert_eq!(offered(None, Some(1)), sent);

        let tools = BuiltinTools::new(Vec::new(), Environment::default()).with_outside(outside, Some(0));
        let found = tools
            .execute("find_tools", json!({ "names": ["lab__echo"] }), place(false))
            .await;
        assert!(
            matches!(found, ToolResult::Ok { output } if output.as_str().is_some_and(|text| text.contains("Says it again.")))
        );
        let empty = tools.execute("use_tool", json!({}), place(false)).await;
        assert!(matches!(empty, ToolResult::Error { message } if message.contains("`arguments`")));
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
        assert!(is_built_in(FIND_TOOLS) && is_built_in(USE_TOOL));
    }
}
