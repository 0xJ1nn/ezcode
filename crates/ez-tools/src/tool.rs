//! What every tool shares: its name, its schema and the context one call runs in.

use ez_protocol::ToolResult;
use serde_json::Value;
use std::future::Future;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

/// The project and the turn a tool call runs in.
#[derive(Debug, Clone)]
pub struct Context {
    /// The project directory every path the tool opens must resolve inside.
    pub cwd: PathBuf,
    /// Cancelled when the user stops the turn, so a long call can stop early.
    pub cancel: CancellationToken,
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

/// Turns what a tool produced, or why it failed, into the result the model reads.
pub(crate) fn text_result(result: Result<String, String>) -> ToolResult {
    match result {
        Ok(text) => ToolResult::Ok {
            output: Value::String(text),
        },
        Err(message) => ToolResult::Error { message },
    }
}
