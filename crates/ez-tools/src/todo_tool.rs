//! The todo tool: the model's own list of steps, sent whole each time it changes.

use crate::tool::{Context, Tool, text_result};
use ez_protocol::ToolResult;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

/// How far a step is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Status {
    Pending,
    InProgress,
    Done,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Step {
    /// A few words that say what the step does.
    text: String,
    status: Status,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TodoInput {
    /// Every step, in order, including the ones that are done.
    items: Vec<Step>,
}

/// Keeps the list of steps the user watches. The list lives in the call itself.
#[derive(Debug, Default, Clone, Copy)]
pub struct TodoTool;

impl Tool for TodoTool {
    fn name(&self) -> &'static str {
        "todo"
    }

    fn description(&self) -> &'static str {
        "Show the user your plan as a list of steps. Use it for work with three or more steps, and call it again with the whole list when a step starts or ends. Keep one step in_progress."
    }

    fn input_schema(&self) -> Value {
        schemars::schema_for!(TodoInput).to_value()
    }

    async fn run(&self, input: Value, _ctx: &Context) -> ToolResult {
        text_result(summary(input))
    }
}

fn summary(input: Value) -> Result<String, String> {
    let TodoInput { items } = serde_json::from_value(input)
        .map_err(|error| format!("todo takes {{ items: [{{ text, status }}] }}: {error}"))?;
    if items.iter().any(|step| step.text.trim().is_empty()) {
        return Err("every step needs a text".to_owned());
    }
    let done = items.iter().filter(|step| step.status == Status::Done).count();
    Ok(format!("{done} of {} done", items.len()))
}

#[cfg(test)]
mod tests {
    use super::summary;
    use serde_json::json;

    #[test]
    fn counts_what_is_done_and_refuses_what_it_cannot_show() {
        let items = json!({ "items": [
            { "text": "read", "status": "done" },
            { "text": "fix", "status": "in_progress" },
        ] });
        assert_eq!(summary(items).as_deref(), Ok("1 of 2 done"));
        assert_eq!(summary(json!({ "items": [] })).as_deref(), Ok("0 of 0 done"));
        for bad in [
            json!({ "items": [{ "text": " ", "status": "done" }] }),
            json!({ "items": [{ "text": "x", "status": "maybe" }] }),
            json!({}),
        ] {
            assert!(summary(bad).is_err());
        }
    }
}
