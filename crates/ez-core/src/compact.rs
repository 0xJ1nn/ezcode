//! Compacting: the model sums up the conversation, and goes on from the summary.

use ez_models::{AnyProvider, Limits, Message, Request, is_too_long};
use ez_protocol::{Event, MemberState, ToolResult};
use tokio_util::sync::CancellationToken;

use crate::context::estimate;
use crate::images::readable;
use crate::plan_mode::without_note;
use crate::reply::{Reply, StreamEnd, read_reply};
use crate::routes::{Asked, Part};
use crate::session::Session;
use crate::turn::ToolExecutor;

pub(crate) const ASK: &str = "Sum up this conversation so the work can go on from your summary alone. Do not call tools. \
Write what the user asked for, in their words where they matter; what was decided and why; \
which files were read, changed or created, and what is in them that matters now; commands that work; \
errors met and how they were solved; and exactly what is left to do next.";

/// What the model is told before a summary, so it reads it as the past and not as a request.
const LEAD: &str = "This is a summary of the conversation so far. Go on from here.\n\n";

/// The most tokens that stay word for word when a conversation is compacted in the middle of a turn.
pub(crate) const KEEP: u64 = 20_000;

/// How many letters of a tool result go into a summary when the whole conversation is too long to sum up.
pub(crate) const SHORT: usize = 2_000;

/// Where a compaction keeps the prompt and trailing messages intact.
pub(crate) struct CompactSplit {
    pub(crate) tail_from: usize,
    pub(crate) prompt: Option<std::ops::Range<usize>>,
}

/// Computes which prefix of `messages` is summarized while keeping `keep` trailing tokens and the latest prompt.
pub(crate) fn compact_split(messages: &[Message], keep: u64) -> Option<CompactSplit> {
    let latest = latest_prompt(messages);
    let from = recent(messages, keep);
    let total = messages.len();
    let (tail_from, prompt) = match latest {
        Some(at) if from > at => {
            let end = at + prompt_block(messages, at);
            (from.max(end), Some(at..end))
        }
        _ => (from, None),
    };
    let kept = |index: usize| {
        prompt
            .as_ref()
            .is_some_and(|range: &std::ops::Range<usize>| range.contains(&index))
            || index >= tail_from
    };
    let summarized: u64 = messages
        .iter()
        .enumerate()
        .filter(|(index, _)| !kept(*index))
        .map(|(_, message)| estimate(std::slice::from_ref(message)))
        .sum();
    if summarized < keep || (tail_from == total && prompt.is_none()) {
        return None;
    }
    Some(CompactSplit { tail_from, prompt })
}

/// How compacting ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompactEnd {
    /// The conversation is now the summary.
    Done,
    /// There is no conversation to sum up.
    Nothing,
    /// The user stopped it; the conversation is as it was.
    Stopped,
    /// The provider failed; the conversation is as it was.
    Failed(String),
}

impl Session {
    /// Replaces the conversation with the model's own summary of it.
    pub async fn compact<P: AnyProvider, T: ToolExecutor>(
        &mut self,
        provider: &P,
        tools: &T,
        cancel: CancellationToken,
    ) -> CompactEnd {
        self.emit_status(MemberState::Thinking);
        let asked = self.chosen(provider);
        let end = self.sum_up(&asked, tools, &cancel, self.messages.len(), None).await;
        self.emit_status(MemberState::Idle);
        end
    }

    /// Compacts the conversation in the middle of a turn. The last messages stay word for word.
    pub(crate) async fn make_room<T: ToolExecutor>(
        &mut self,
        asked: &Asked<'_>,
        tools: &T,
        cancel: &CancellationToken,
    ) -> CompactEnd {
        // The newest prompt always stays word for word, even when tool messages after it fill the budget.
        let compact_at = asked.limits().compact_at;
        let keep = compact_at.map_or(0, |limit| KEEP.min(limit / 4));
        if let Some((summary, tail_from, prompt)) = self.take_precompacted(cancel).await {
            return self.apply_summary(summary, tail_from, prompt);
        }
        let Some(split) = compact_split(&self.messages, keep) else {
            return CompactEnd::Nothing;
        };
        self.sum_up(asked, tools, cancel, split.tail_from, split.prompt).await
    }

    /// Puts a summary in the place of the conversation outside the prompt and the trailing messages.
    async fn sum_up<T: ToolExecutor>(
        &mut self,
        asked: &Asked<'_>,
        tools: &T,
        cancel: &CancellationToken,
        tail_from: usize,
        prompt: Option<std::ops::Range<usize>>,
    ) -> CompactEnd {
        self.precompact.clear();
        let kept_at = |index: usize| prompt.as_ref().is_some_and(|range| range.contains(&index)) || index >= tail_from;
        let replied = self
            .messages
            .iter()
            .enumerate()
            .any(|(index, message)| !kept_at(index) && matches!(message, Message::Model { .. }));
        if !replied {
            return CompactEnd::Nothing;
        }
        let helper = self.helper(Part::Summary, asked, cancel).await;
        let mut written = self.summary_of(helper.as_ref().unwrap_or(asked), tools, cancel).await;
        if let (Some(helper), Err(CompactEnd::Failed(why))) = (&helper, &written) {
            self.step_in(asked.model.clone(), helper.model.clone(), why.clone());
            written = self.summary_of(asked, tools, cancel).await;
        }
        let summary = match written {
            Ok(summary) => summary,
            Err(end) => return end,
        };
        self.apply_summary(summary, tail_from, prompt)
    }

    /// Replaces the prefix with `summary`, keeping the prompt block and trailing messages intact.
    fn apply_summary(
        &mut self,
        summary: String,
        tail_from: usize,
        prompt: Option<std::ops::Range<usize>>,
    ) -> CompactEnd {
        let kept_at = |index: usize| prompt.as_ref().is_some_and(|range| range.contains(&index)) || index >= tail_from;
        let kept: Vec<Message> = self
            .messages
            .iter()
            .enumerate()
            .filter(|(index, _)| kept_at(*index))
            .map(|(_, message)| message.clone())
            .collect();
        let kept_prompt = prompt.and_then(|range| match self.messages.get(range.start) {
            Some(Message::User { text }) => {
                let images = self.messages[range]
                    .iter()
                    .filter_map(|message| match message {
                        Message::Image(image) => Some(image.clone()),
                        _ => None,
                    })
                    .collect();
                Some((without_note(text), images))
            }
            _ => None,
        });
        let tail_kept = self.messages.len().saturating_sub(tail_from);
        self.messages
            .retain(|message| matches!(message, Message::System { .. }));
        self.messages.push(summary_message(&summary));
        let (prompt, prompt_images) = kept_prompt.map_or((None, Vec::new()), |(text, images)| (Some(text), images));
        self.emit(Event::SessionCompacted {
            session_id: self.id.clone(),
            summary,
            kept: tail_kept as u64,
            prompt,
            prompt_images,
        });
        self.messages.extend(kept);
        self.repeat_mode();
        self.loops.reset();
        self.counted = None;
        CompactEnd::Done
    }

    /// Has one model write the summary, of a shortened conversation when the whole one is too long for it.
    async fn summary_of<T: ToolExecutor>(
        &mut self,
        asked: &Asked<'_>,
        tools: &T,
        cancel: &CancellationToken,
    ) -> Result<String, CompactEnd> {
        let mut messages = self.messages.clone();
        messages.push(Message::User { text: ASK.to_owned() });
        let mut answer = self.ask_for_summary(asked, tools, cancel, messages.clone()).await;
        if let (_, StreamEnd::Failed { message, .. }) = &answer
            && is_too_long(message)
        {
            messages.iter_mut().for_each(shorten);
            answer = self.ask_for_summary(asked, tools, cancel, messages).await;
        }
        let summary = match answer {
            (_, StreamEnd::Stopped) => return Err(CompactEnd::Stopped),
            (_, StreamEnd::Failed { message, .. }) => return Err(CompactEnd::Failed(message)),
            (reply, StreamEnd::Done) => reply.text.trim().to_owned(),
        };
        if summary.is_empty() {
            return Err(CompactEnd::Failed(
                "the model wrote no summary; nothing changed".to_owned(),
            ));
        }
        Ok(summary)
    }

    async fn ask_for_summary<T: ToolExecutor>(
        &mut self,
        asked: &Asked<'_>,
        tools: &T,
        cancel: &CancellationToken,
        messages: Vec<Message>,
    ) -> (Reply, StreamEnd) {
        let request = Request {
            session_id: self.id.clone(),
            message_id: self.next_message_id(),
            model: asked.model.clone(),
            messages: readable(&messages, &asked.limits()),
            // Some providers refuse a conversation with tool calls when the tools are left out.
            tools: crate::turn::offered_tools(&asked.limits(), tools),
            effort: self.controls.effort(),
            limits: Limits::default(),
        };
        read_reply(asked.stream(request), cancel, |event| {
            // The summary is not a reply to the user, but it does cost.
            if matches!(event, Event::MessageDone { .. }) {
                self.emit_from(&asked.model, event);
            }
        })
        .await
    }
}

/// Where the newest message the user wrote starts, not the summary the model's words went into.
fn latest_prompt(messages: &[Message]) -> Option<usize> {
    let summary = messages
        .iter()
        .position(|message| !matches!(message, Message::System { .. }))
        .filter(|&at| matches!(&messages[at], Message::User { text } if text.starts_with(LEAD)));
    messages
        .iter()
        .enumerate()
        .rev()
        .find(|&(at, message)| Some(at) != summary && matches!(message, Message::User { .. }))
        .map(|(at, _)| at)
        .or(summary)
}

/// The newest prompt and the images that belong to it, which stay together.
fn prompt_block(messages: &[Message], at: usize) -> usize {
    1 + messages[at + 1..]
        .iter()
        .take_while(|message| matches!(message, Message::Image(_)))
        .count()
}

/// Where the last messages begin that have at most `keep` tokens. A tool result stays with its call, and an
/// image with its message.
fn recent(messages: &[Message], keep: u64) -> usize {
    let mut from = messages.len();
    let mut tokens = 0;
    for (at, message) in messages.iter().enumerate().rev() {
        tokens += estimate(std::slice::from_ref(message));
        if tokens > keep || matches!(message, Message::System { .. }) {
            break;
        }
        if !matches!(message, Message::Tool { .. } | Message::Image(_)) {
            from = at;
        }
    }
    from
}

/// Shortens every tool result in `messages` to at most `max_chars` characters.
pub(crate) fn shorten_messages(messages: &mut [Message], max_chars: usize) {
    for message in messages {
        shorten_to(message, max_chars);
    }
}

/// Cuts what a tool returned down to its beginning, without its pictures.
fn shorten(message: &mut Message) {
    shorten_to(message, SHORT);
}

fn shorten_to(message: &mut Message, max_chars: usize) {
    let Message::Tool { result, .. } = message else {
        return;
    };
    if let ToolResult::Pictures { text, .. } = result {
        *result = ToolResult::Ok {
            output: std::mem::take(text).into(),
        };
    }
    if let ToolResult::Ok { output } = result {
        let text = output.to_string();
        if text.len() > max_chars {
            let start: String = text.chars().take(max_chars).collect();
            *output = format!("{start}… (cut)").into();
        }
    }
}

/// The summary as the model reads it, live and after a resume.
pub(crate) fn summary_message(summary: &str) -> Message {
    Message::User {
        text: format!("{LEAD}{summary}"),
    }
}
