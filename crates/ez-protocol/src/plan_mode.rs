//! A plan: what the model would do, for the user to read before any of it is done.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::settings::PermissionMode;

/// What a session would do, written in Plan mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// What is wrong or wanted, and how the plan answers it, in a few sentences.
    pub say: String,
    /// What is done, in order.
    pub steps: Vec<PlanStep>,
    /// How it is checked that the work is right, such as the command of the tests.
    pub check: String,
}

impl Plan {
    /// Whether it has at least one step, and every text says something.
    #[must_use]
    pub fn is_whole(&self) -> bool {
        let mut texts = self.steps.iter().map(|step| &step.text).chain([&self.say, &self.check]);
        !self.steps.is_empty() && texts.all(|text| !text.trim().is_empty())
    }
}

/// One step of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanStep {
    /// What the step does, in one line.
    pub text: String,
    /// The file it changes, from the project's folder, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// What became of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlanState {
    /// It waits for the user.
    Open,
    /// It is out of the way, and nothing of it was done.
    PutAway,
    /// It is being done, or was.
    Accepted {
        /// The mode it is built in.
        mode: PermissionMode,
        /// The message that told the model to build it.
        message_id: String,
    },
}

/// The plan as text, for a prompt, a file or a model.
impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}\n", self.say.trim())?;
        for (number, step) in (1..).zip(&self.steps) {
            write!(f, "{number}. {}", step.text.trim())?;
            if let Some(file) = &step.file {
                write!(f, " ({file})")?;
            }
            writeln!(f)?;
        }
        write!(f, "\nChecked by: {}", self.check.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::{Plan, PlanStep};

    #[test]
    fn a_plan_reads_as_text() {
        let step = |text: &str, file: Option<&str>| PlanStep {
            text: text.to_owned(),
            file: file.map(str::to_owned),
        };
        let plan = Plan {
            say: "The timer is wrong.\n".to_owned(),
            steps: vec![step("One source of time", Some("src/clock.rs")), step("Read it", None)],
            check: "cargo test".to_owned(),
        };
        let text = "The timer is wrong.\n\n1. One source of time (src/clock.rs)\n2. Read it\n\nChecked by: cargo test";
        assert_eq!(plan.to_string(), text);
    }
}
