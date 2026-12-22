//! The model's to-do list, from the last call of its todo tool.

use serde_json::Value;

/// How far a step is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoStatus {
    /// Not started.
    Pending,
    /// Being worked on.
    InProgress,
    /// Finished.
    Done,
}

/// One step of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoItem {
    /// What the step does.
    pub text: String,
    /// How far it is.
    pub status: TodoStatus,
}

/// Reads the list from a call's arguments. A list that cannot be read leaves the one shown alone.
pub(super) fn read_todo(input: &Value) -> Option<Vec<TodoItem>> {
    let step = |item: &Value| {
        let status = match item.get("status")?.as_str()? {
            "pending" => TodoStatus::Pending,
            "in_progress" => TodoStatus::InProgress,
            "done" => TodoStatus::Done,
            _ => return None,
        };
        let text = item.get("text")?.as_str()?.to_owned();
        Some(TodoItem { text, status })
    };
    input.get("items")?.as_array()?.iter().map(step).collect()
}
