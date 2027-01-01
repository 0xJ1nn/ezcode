//! What every tool shares: its name, its schema and the context one call runs in.

use crate::sites::Sites;
use ez_protocol::{Environment, ToolResult};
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

    /// Whether calls to this tool with `input` only read and may run alongside other such calls.
    fn parallel_safe(&self, _input: &Value) -> bool {
        false
    }

    /// Runs one call, returning a result the model reads instead of failing the session.
    fn run(&self, input: Value, ctx: &Context) -> impl Future<Output = ToolResult> + Send;
}

/// The schema of a tool's arguments, with the top-level object type providers require.
pub(crate) fn input_schema<T: schemars::JsonSchema>() -> Value {
    let schema = schemars::schema_for!(T).to_value();
    let choices = schema
        .get("oneOf")
        .or_else(|| schema.get("anyOf"))
        .and_then(Value::as_array);
    let mut flat = choices
        .and_then(|branches| flatten_choices(&schema, branches))
        .unwrap_or(schema);
    if let Some(object) = flat.as_object_mut() {
        object.insert("type".to_owned(), serde_json::json!("object"));
    }
    flat
}

/// Turns action variants into one object schema with an action enum, as strict providers require.
fn flatten_choices(schema: &Value, branches: &[Value]) -> Option<Value> {
    let mut properties = serde_json::Map::new();
    let mut actions = Vec::new();
    let mut told = Vec::new();
    for branch in branches {
        let Some(branch_properties) = branch.get("properties").and_then(Value::as_object) else {
            continue;
        };
        let action = branch_properties.get("action")?;
        let name = action.get("const").and_then(Value::as_str).map(str::to_owned)?;
        if let Some(description) = branch.get("description").and_then(Value::as_str) {
            told.push(format!("{name}: {description}"));
        }
        actions.push(Value::String(name));
        for (field, value) in branch_properties {
            if field != "action" {
                properties.entry(field.clone()).or_insert_with(|| value.clone());
            }
        }
    }
    if actions.is_empty() {
        return None;
    }
    let mut action = serde_json::Map::new();
    action.insert("type".to_owned(), Value::String("string".to_owned()));
    action.insert("enum".to_owned(), Value::Array(actions));
    if !told.is_empty() {
        action.insert("description".to_owned(), Value::String(told.join("; ")));
    }
    properties.insert("action".to_owned(), Value::Object(action));
    let mut object = serde_json::Map::new();
    for key in ["$schema", "title", "description", "$defs"] {
        if let Some(value) = schema.get(key) {
            object.insert(key.to_owned(), value.clone());
        }
    }
    object.insert("type".to_owned(), Value::String("object".to_owned()));
    object.insert("properties".to_owned(), Value::Object(properties));
    object.insert("required".to_owned(), serde_json::json!(["action"]));
    object.insert("additionalProperties".to_owned(), Value::Bool(false));
    Some(Value::Object(object))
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
