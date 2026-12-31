//! The jobs tool: list, read output from, or stop background shell jobs.

use ez_protocol::ToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::jobs::JobStore;
use crate::tool::{Context, Tool, text_result};

/// Structured operations on background shell jobs.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum JobsInput {
    /// Lists all background jobs started in this session with their id, status, and command.
    List,
    /// Reads the recent output and current status of a background job.
    Output {
        /// The job id returned when the background command started (for example `j-1`).
        id: String,
        /// Maximum trailing lines to return (200 by default).
        tail_lines: Option<usize>,
    },
    /// Stops a running background job and its child processes.
    Stop {
        /// The job id to stop.
        id: String,
    },
}

/// Manages background commands started with `shell` (`background: true`).
#[derive(Debug, Clone, Default)]
pub struct JobsTool {
    store: JobStore,
}

impl JobsTool {
    /// Creates a `jobs` tool backed by `store`.
    pub fn new(store: JobStore) -> Self {
        Self { store }
    }

    /// Whether `input` is a read-only `jobs` action (`list` or `output`).
    pub fn parallel_safe_input(input: &Value) -> bool {
        matches!(input.get("action").and_then(Value::as_str), Some("list" | "output"))
    }
}

impl Tool for JobsTool {
    fn name(&self) -> &'static str {
        "jobs"
    }

    fn description(&self) -> &'static str {
        "List, inspect output from, or stop background shell jobs started with `shell`."
    }

    fn input_schema(&self) -> Value {
        crate::tool::input_schema::<JobsInput>()
    }

    fn parallel_safe(&self, input: &Value) -> bool {
        Self::parallel_safe_input(input)
    }

    async fn run(&self, input: Value, _ctx: &Context) -> ToolResult {
        text_result(self.execute(input).await)
    }
}

impl JobsTool {
    async fn execute(&self, input: Value) -> Result<String, String> {
        let parsed: JobsInput = serde_json::from_value(input)
            .map_err(|error| format!("jobs takes {{ action: list | output | stop, id?, tail_lines? }}: {error}"))?;
        match parsed {
            JobsInput::List => Ok(self.store.list()),
            JobsInput::Output { id, tail_lines } => self.store.output(&id, tail_lines).await,
            JobsInput::Stop { id } => self.store.stop(&id).await,
        }
    }
}
