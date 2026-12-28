//! What the context is made of. Everything but the total is an estimate from the length of the text.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use crate::store::{AppState, TranscriptItem};
use crate::theme::Hue;

/// One part of the context.
pub(super) struct Part {
    pub name: &'static str,
    pub detail: String,
    pub tokens: u64,
    pub hue: Hue,
}

/// Four bytes to a token is the usual rule of thumb.
fn tokens(text: &str) -> u64 {
    (text.len() as u64).div_ceil(4)
}

/// The parts, largest first.
pub(super) fn parts(state: &AppState) -> Vec<Part> {
    let (mut asked, mut said, mut results) = ((0, 0), (0, 0), (0, 0));
    let add = |sum: &mut (u64, u64), size: u64| {
        sum.0 += 1;
        sum.1 += size;
    };
    for item in state.view.transcript.iter().skip(state.view.context_from) {
        match item {
            TranscriptItem::User { text, .. } => add(&mut asked, tokens(text)),
            TranscriptItem::Building { text, .. } => add(&mut asked, tokens(text)),
            TranscriptItem::Reply { text, .. } => add(&mut said, tokens(text)),
            TranscriptItem::Tool { arg, output, .. } => {
                add(
                    &mut results,
                    tokens(arg) + tokens(output.as_deref().unwrap_or_default()),
                );
            }
            TranscriptItem::Thinking { .. }
            | TranscriptItem::Plan { .. }
            | TranscriptItem::Todo { .. }
            | TranscriptItem::Notice { .. }
            | TranscriptItem::Error { .. }
            | TranscriptItem::TurnEnd { .. } => {}
        }
    }
    let known = asked.1 + said.1 + results.1;
    let part = |name, detail: String, tokens, hue| Part {
        name,
        detail,
        tokens,
        hue,
    };
    let summary = state.view.context_summary_tokens;
    let instructions = "ez, AGENTS.md and the tools".to_owned();
    let rest = state.view.context_tokens.saturating_sub(known + summary);
    let mut parts = vec![
        part("tools ran", count(results.0, "call", "calls"), results.1, Hue::Cyan),
        part("replies", count(said.0, "reply", "replies"), said.1, Hue::Acc),
        part("you", count(asked.0, "message", "messages"), asked.1, Hue::Vio),
        part("summary", "compacted conversation".to_owned(), summary, Hue::Rose),
        part("instructions", instructions, rest, Hue::Warn),
    ];
    parts.retain(|part| part.tokens > 0);
    parts.sort_by_key(|part| Reverse(part.tokens));
    parts
}

/// The files the model read since the last compacting, largest first.
pub(super) fn files_read(state: &AppState) -> Vec<(String, u64)> {
    let mut sizes: BTreeMap<&str, u64> = BTreeMap::new();
    for item in state.view.transcript.iter().skip(state.view.context_from) {
        if let TranscriptItem::Tool {
            name,
            arg,
            output: Some(output),
            failed: false,
            ..
        } = item
            && name == "read"
        {
            *sizes.entry(arg).or_default() += tokens(output);
        }
    }
    let mut files: Vec<(String, u64)> = sizes.into_iter().map(|(path, size)| (path.to_owned(), size)).collect();
    files.sort_by_key(|(_, size)| Reverse(*size));
    files
}

fn count(number: u64, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}
