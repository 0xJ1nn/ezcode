//! What a session does, step by step, and how long each took.

use ez_client::reading::{output, subject};
use ez_protocol::ToolResult;
use serde_json::Value;

use super::Tale;
use crate::session::{Kind, Outcome, Part, Seconds, Step};
use crate::times::span;

impl Tale {
    pub(super) fn begin_step(&mut self, call: String, name: &str, input: &Value, now: Option<Seconds>) {
        let (kind, what) = what(name);
        let step = Step {
            kind,
            call,
            what: what.to_owned(),
            more: subject(name, input),
            took: String::new(),
            outcome: Outcome::Running(now),
        };
        let end = self.end();
        if let Some(Part::Steps { steps, took: None, .. }) = self.talk[..end].last_mut() {
            steps.push(step);
            return;
        }
        self.put(Part::Steps {
            took: None,
            since: now,
            steps: vec![step],
            open: true,
        });
    }

    pub(super) fn end_step(&mut self, id: &str, result: ToolResult, now: Option<Seconds>) {
        let all = self.talk.iter_mut().rev().filter_map(|part| match part {
            Part::Steps { steps, .. } => Some(steps),
            _ => None,
        });
        let Some(step) = all.flatten().find(|step| step.call == id) else {
            return;
        };
        if let (Outcome::Running(Some(since)), Some(now)) = (&step.outcome, now) {
            step.took = span(now - since);
        }
        let said = match result {
            ToolResult::Ok { output } => output,
            ToolResult::Pictures { text, .. } => text.into(),
            ToolResult::Error { message } => {
                step.outcome = Outcome::Failed {
                    what: "Failed".to_owned(),
                    why: message,
                };
                return;
            }
        };
        if step.more.is_empty() {
            step.more = output(&said).lines().next().unwrap_or_default().to_owned();
        }
        step.outcome = Outcome::Plain;
    }

    /// Closes the steps that go on, and says how long they took.
    pub(super) fn end_steps(&mut self, now: Option<Seconds>) {
        for part in self.talk.iter_mut().rev() {
            let Part::Steps { took, since, steps, .. } = part else {
                continue;
            };
            if took.is_some() {
                break;
            }
            let began = since.take();
            *took = Some(
                now.zip(began)
                    .map_or_else(String::new, |(now, began)| span(now - began)),
            );
            for step in steps {
                if matches!(step.outcome, Outcome::Running(_)) {
                    step.outcome = Outcome::Plain;
                }
            }
        }
    }
}

/// The sign of a tool and what it did, in a word or two.
fn what(tool: &str) -> (Kind, &str) {
    match tool {
        "read" => (Kind::Read, "Read"),
        "search" => (Kind::Search, "Search"),
        "edit" => (Kind::Change, "Edit"),
        "write" => (Kind::Change, "Write"),
        "shell" => (Kind::Command, "Run"),
        "git" => (Kind::Command, "Git"),
        "web" => (Kind::Web, "Web"),
        "todo" => (Kind::Plan, "Plan"),
        "skill" => (Kind::Other, "Skill"),
        other => (Kind::Other, other),
    }
}
