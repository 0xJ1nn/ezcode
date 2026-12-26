//! What every tool shares: its name, its schema and the context one call runs in.

use crate::environment::Environment;
use crate::sites::Sites;
use ez_protocol::ToolResult;
use ez_sandbox::Fence;

use serde_json::Value;
use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// The project and the turn a tool call runs in.
#[derive(Debug, Clone)]
pub struct Context {
    /// The project directory every path the tool opens must resolve inside.
    pub cwd: PathBuf,
    /// Cancelled when the user stops the turn, so a long call can stop early.
    pub cancel: CancellationToken,
    /// The variables its commands start with.
    pub env: Environment,
    /// Folders outside the project the read tool opens files from, such as those of skills.
    pub readable: Vec<PathBuf>,
    /// Files a tool passes over when it comes across them.
    pub closed: ClosedFiles,
    /// The sandbox a command runs in. Without one it has the rights of the user.
    pub fence: Option<Fence>,
    /// Who to ask about the sites a command in the sandbox wants to reach. Without it there is no network.
    pub sites: Option<Sites>,
}

/// Says which files, given from the project's root, a rule keeps from the model.
#[derive(Clone)]
pub struct ClosedFiles(Arc<dyn Fn(&str) -> bool + Send + Sync>);

impl ClosedFiles {
    /// Files are closed when `closed` says so.
    pub fn new(closed: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(closed))
    }

    /// Whether this file is one of them.
    pub fn contains(&self, path: &str) -> bool {
        (self.0)(path)
    }
}

impl Default for ClosedFiles {
    fn default() -> Self {
        Self::new(|_| false)
    }
}

impl fmt::Debug for ClosedFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ClosedFiles")
    }
}

/// A capability a model can call, with the schema that tells it what to send.
pub trait Tool {
    /// The name the model sends in its call.
    fn name(&self) -> &'static str;

    /// One line for the model's list of tools.
    fn description(&self) -> &'static str;

    /// The JSON Schema of the arguments the tool accepts.
    fn input_schema(&self) -> Value;

    /// Runs one call, returning a result the model reads instead of failing the session.
    fn run(&self, input: Value, ctx: &Context) -> impl Future<Output = ToolResult> + Send;
}

/// The schema of a tool's arguments, with the top-level object type providers require.
pub(crate) fn input_schema<T: schemars::JsonSchema>() -> Value {
    let mut schema = schemars::schema_for!(T).to_value();
    if let Some(object) = schema.as_object_mut() {
        object.insert("type".to_owned(), serde_json::json!("object"));
    }
    schema
}

/// Turns what a tool produced, or why it failed, into the result the model reads.
pub(crate) fn text_result(result: Result<String, String>) -> ToolResult {
    match result {
        Ok(text) => ToolResult::Ok {
            output: Value::String(text),
        },
        Err(message) => ToolResult::Error { message },
    }
}
