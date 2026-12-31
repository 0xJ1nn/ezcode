//! Tools that are not part of ez, such as those of an MCP server, and the names a model calls them by.

use std::collections::BTreeMap;
use std::fmt;
use std::pin::Pin;
use std::sync::Arc;

use ez_protocol::ToolResult;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

/// Between the server and the tool in a name. No tool of ez has it in its own.
const BETWEEN: &str = "__";

/// The longest name every provider takes. OpenAI and Bedrock refuse a longer one, others allow 128.
const LONGEST: usize = 64;

/// A tool somebody else brings.
pub trait OutsideTool: Send + Sync {
    /// Who brings it, as the user named them.
    fn server(&self) -> &str;

    /// What they call it.
    fn name(&self) -> &str;

    /// What it does, in their words.
    fn description(&self) -> &str;

    /// The JSON Schema of its arguments.
    fn input_schema(&self) -> Value;

    /// Whether this tool only reads and may run alongside other such calls.
    fn parallel_safe(&self) -> bool {
        false
    }

    /// Runs one call.
    fn run(&self, input: Value, cancel: CancellationToken) -> Pin<Box<dyn Future<Output = ToolResult> + Send + '_>>;
}

/// The same tool of the same server came twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameTaken(pub String);

impl fmt::Display for NameTaken {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "there is already a tool named {}", self.0)
    }
}

impl std::error::Error for NameTaken {}

/// The outside tools of a session, by the name a model calls them by.
#[derive(Clone, Default)]
pub struct OutsideTools(BTreeMap<String, Arc<dyn OutsideTool>>);

impl OutsideTools {
    /// Takes in a tool, and says what it is called here.
    pub fn add(&mut self, tool: Arc<dyn OutsideTool>) -> Result<String, NameTaken> {
        let name = call_name(tool.server(), tool.name());
        if self.0.contains_key(&name) {
            return Err(NameTaken(name));
        }
        self.0.insert(name.clone(), tool);
        Ok(name)
    }

    /// Every tool and its name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &dyn OutsideTool)> {
        self.0.iter().map(|(name, tool)| (name.as_str(), tool.as_ref()))
    }

    /// The tool of this name.
    pub fn get(&self, name: &str) -> Option<&dyn OutsideTool> {
        self.0.get(name).map(AsRef::as_ref)
    }

    /// Whether the named tool only reads and may run alongside other such calls.
    pub fn is_parallel_safe(&self, name: &str) -> bool {
        self.0.get(name).is_some_and(|tool| tool.parallel_safe())
    }

    /// Runs a tool until it answers or the user stops it. `None` when there is no such tool.
    pub async fn run(&self, name: &str, input: Value, cancel: CancellationToken) -> Option<ToolResult> {
        let tool = self.0.get(name)?;
        let stopped = cancel.clone();
        Some(tokio::select! {
            biased;
            // A server that does not listen must not hold up the user.
            () = stopped.cancelled() => ToolResult::Error { message: format!("{name} was stopped") },
            result = tool.run(input, cancel) => result,
        })
    }
}

impl fmt::Debug for OutsideTools {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_set().entries(self.0.keys()).finish()
    }
}

/// `linear` and `create_issue` make `linear__create_issue`. Where that would not be a name every provider takes,
/// or could mean two tools, a short mark of the original ends it, so two tools never share a name by accident.
fn call_name(server: &str, tool: &str) -> String {
    let clean = |text: &str| -> String {
        let fits = |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '_' | '-');
        text.chars().map(|sign| if fits(sign) { sign } else { '_' }).collect()
    };
    let name = format!("{}{BETWEEN}{}", clean(server), clean(tool));
    let plain = name == format!("{server}{BETWEEN}{tool}");
    let clear = !server.contains(BETWEEN) && !server.ends_with('_') && !server.is_empty() && !tool.is_empty();
    if plain && clear && name.len() <= LONGEST {
        return name;
    }
    let mark = format!("_{:08x}", mark(server, tool));
    let kept: String = name.chars().take(LONGEST - mark.len()).collect();
    if kept.contains(BETWEEN) {
        return format!("{kept}{mark}");
    }
    // The name of the server alone fills it. The two signs stay, since they tell an outside tool from ours.
    let kept: String = kept.chars().take(LONGEST - mark.len() - BETWEEN.len()).collect();
    format!("{kept}{BETWEEN}{}", &mark[1..])
}

/// FNV-1a. It stays the same in every version of ez, which rules written for a name rely on.
fn mark(server: &str, tool: &str) -> u32 {
    let signs = server.bytes().chain([0]).chain(tool.bytes());
    signs.fold(0x811c_9dc5, |mark, sign| {
        (mark ^ u32::from(sign)).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ez_protocol::ToolResult;
    use serde_json::{Value, json};
    use tokio_util::sync::CancellationToken;

    use super::{LONGEST, NameTaken, OutsideTool, OutsideTools, call_name};

    struct Never;

    impl OutsideTool for Never {
        fn server(&self) -> &str {
            "linear"
        }

        fn name(&self) -> &str {
            "wait"
        }

        fn description(&self) -> &str {
            "Never answers."
        }

        fn input_schema(&self) -> Value {
            json!({ "type": "object" })
        }

        fn run(
            &self,
            _input: Value,
            _cancel: CancellationToken,
        ) -> std::pin::Pin<Box<dyn Future<Output = ToolResult> + Send + '_>> {
            Box::pin(std::future::pending())
        }
    }

    #[test]
    fn a_name_is_the_server_and_the_tool() {
        assert_eq!(call_name("linear", "create_issue"), "linear__create_issue");
        assert_eq!(call_name("my-files", "read"), "my-files__read");
    }

    #[test]
    fn every_name_is_one_all_providers_take() {
        let long = "x".repeat(200);
        for (server, tool) in [
            ("linear", "issues.create"),
            ("mein büro", "öffnen"),
            ("", ""),
            (long.as_str(), "read"),
            ("linear", long.as_str()),
        ] {
            let name = call_name(server, tool);
            let fits = |sign: char| sign.is_ascii_alphanumeric() || sign == '_' || sign == '-';
            assert!(name.len() <= LONGEST && name.chars().all(fits), "{name}");
            assert!(name.contains("__"), "{name}");
            assert_eq!(name, call_name(server, tool), "the same every time");
        }
    }

    #[test]
    fn two_tools_never_share_a_name() {
        let long = "x".repeat(80);
        let pairs = [
            (("a", "b.c"), ("a", "b_c")),
            (("a__b", "c"), ("a", "b__c")),
            (("a_", "b"), ("a", "_b")),
            ((long.as_str(), "one"), (long.as_str(), "two")),
        ];
        for (one, other) in pairs {
            assert_ne!(call_name(one.0, one.1), call_name(other.0, other.1));
        }
    }

    #[test]
    fn the_same_tool_comes_once() {
        let mut tools = OutsideTools::default();
        assert_eq!(tools.add(Arc::new(Never)).as_deref(), Ok("linear__wait"));
        assert_eq!(tools.add(Arc::new(Never)), Err(NameTaken("linear__wait".to_owned())));
    }

    #[tokio::test]
    async fn a_tool_that_never_answers_ends_when_the_user_stops() {
        let mut tools = OutsideTools::default();
        assert!(tools.add(Arc::new(Never)).is_ok());
        let cancel = CancellationToken::new();
        let stop = cancel.clone();
        let (result, ()) = tokio::join!(
            tools.run("linear__wait", json!({}), cancel),
            async move { stop.cancel() }
        );
        assert!(matches!(result, Some(ToolResult::Error { message }) if message.contains("stopped")));
        assert_eq!(
            tools.run("linear__gone", json!({}), CancellationToken::new()).await,
            None
        );
    }
}
