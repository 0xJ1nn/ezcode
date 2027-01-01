//! The plan tool: what the model would do, for the user to read first. The plan lives in the call itself.

use crate::tool::{Context, Tool, text_result};
use ez_protocol::{Plan, ToolResult};
use serde_json::Value;

/// Takes the plan of a session in Plan mode.
#[derive(Debug, Default, Clone, Copy)]
pub struct PlanTool;

impl Tool for PlanTool {
    fn name(&self) -> &'static str {
        "plan"
    }

    fn description(&self) -> &'static str {
        "Give the user your whole plan to read, in Plan mode only. Nothing is done before they take it. It ends your turn, so call it last, and again with the whole plan when they want it changed."
    }

    fn input_schema(&self) -> Value {
        crate::tool::input_schema::<Plan>()
    }

    async fn run(&self, input: Value, _ctx: &Context) -> ToolResult {
        text_result(taken(input))
    }
}

fn taken(input: Value) -> Result<String, String> {
    let plan: Plan = serde_json::from_value(input)
        .map_err(|error| format!("plan takes {{ say, steps: [{{ text, file }}], check }}: {error}"))?;
    let texts = plan.steps.iter().map(|step| &step.text);
    if plan.steps.is_empty() || texts.chain([&plan.say, &plan.check]).any(|text| text.trim().is_empty()) {
        return Err("a plan needs say, check and at least one step, each with a text".to_owned());
    }
    Ok("the user has the plan, and decides what becomes of it".to_owned())
}

#[cfg(test)]
mod tests {
    use super::taken;
    use serde_json::json;

    #[test]
    fn takes_a_whole_plan_and_refuses_one_with_gaps() {
        let plan = |say: &str, step: &str, check: &str| json!({ "say": say, "steps": [{ "text": step, "file": "a.rs" }], "check": check });
        assert!(taken(plan("why", "do it", "cargo test")).is_ok());
        let bare = json!({ "say": "why", "steps": [{ "text": "do it" }], "check": "look" });
        assert!(taken(bare).is_ok());
        for bad in [
            plan(" ", "do it", "look"),
            plan("why", "", "look"),
            plan("why", "do it", ""),
            json!({ "say": "why", "steps": [], "check": "look" }),
            json!({}),
        ] {
            assert!(taken(bad).is_err());
        }
    }
}
