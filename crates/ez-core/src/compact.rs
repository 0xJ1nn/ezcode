//! Context size estimation and deterministic compaction with a visible summary.

use ez_models::Message;

/// Result of compacting older turns into a single visible summary block.
#[derive(Debug, Clone, PartialEq)]
pub struct Compacted {
    /// Updated message list retaining system messages, the summary, and recent turns.
    pub messages: Vec<Message>,
    /// Human-readable summary inserted into the transcript and context.
    pub summary: String,
    /// Approximate tokens reclaimed.
    pub saved_tokens: u64,
}

/// Estimates token count roughly as UTF-8 byte length divided by four.
pub fn estimate_tokens(messages: &[Message]) -> u64 {
    let bytes: usize = messages
        .iter()
        .map(|msg| match msg {
            Message::System { text } | Message::User { text } => text.len() + 12,
            Message::Model { text, calls } => {
                let call_bytes: usize = calls.iter().map(|c| c.name.len() + c.input.to_string().len()).sum();
                text.len() + call_bytes + 16
            }
            Message::Tool { call_id, result } => {
                let body = match result {
                    ez_protocol::ToolResult::Ok { output } => output.to_string().len(),
                    ez_protocol::ToolResult::Error { message } => message.len(),
                };
                call_id.len() + body + 12
            }
        })
        .sum();
    (bytes as u64).div_ceil(4)
}

/// Compacts older non-system messages into a concise summary while keeping the last `keep_recent`.
pub fn compact_messages(messages: &[Message], keep_recent: usize) -> Option<Compacted> {
    let before = estimate_tokens(messages);
    let mut system = Vec::new();
    let mut rest = Vec::new();
    for message in messages {
        if matches!(message, Message::System { .. }) {
            system.push(message.clone());
        } else {
            rest.push(message.clone());
        }
    }
    if rest.len() <= keep_recent {
        return None;
    }
    let split = rest.len() - keep_recent;
    let older = &rest[..split];
    let recent = &rest[split..];
    let mut bullet_lines = Vec::new();
    for msg in older {
        match msg {
            Message::User { text } => {
                let short: String = text.lines().next().unwrap_or("").chars().take(80).collect();
                bullet_lines.push(format!("- user: {short}"));
            }
            Message::Model { text, calls } => {
                if !calls.is_empty() {
                    let names: Vec<&str> = calls.iter().map(|c| c.name.as_str()).collect();
                    bullet_lines.push(format!("- tools called: {}", names.join(", ")));
                }
                if !text.trim().is_empty() {
                    let short: String = text.lines().next().unwrap_or("").chars().take(80).collect();
                    bullet_lines.push(format!("- reply: {short}"));
                }
            }
            Message::Tool { .. } | Message::System { .. } => {}
        }
    }
    let summary = format!(
        "Summary of {} earlier messages:\n{}",
        older.len(),
        bullet_lines.join("\n")
    );
    let mut next = system;
    next.push(Message::System { text: summary.clone() });
    next.extend(recent.iter().cloned());
    let after = estimate_tokens(&next);
    Some(Compacted {
        messages: next,
        summary,
        saved_tokens: before.saturating_sub(after),
    })
}
