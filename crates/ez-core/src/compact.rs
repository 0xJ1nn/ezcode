//! Compacting: the model sums up the conversation, and goes on from the summary.

use ez_models::{Limits, Message, Provider, Request, is_too_long};
use ez_protocol::{Event, MemberState, ToolResult};
use tokio_util::sync::CancellationToken;

use crate::context::estimate;
use crate::images::readable;
use crate::reply::{Reply, StreamEnd, read_reply};
use crate::session::Session;
use crate::turn::ToolExecutor;

const ASK: &str = "Sum up this conversation so the work can go on from your summary alone. Do not call tools. \
Write what the user asked for, in their words where they matter; what was decided and why; \
which files were read, changed or created, and what is in them that matters now; commands that work; \
errors met and how they were solved; and exactly what is left to do next.";

/// What the model is told before a summary, so it reads it as the past and not as a request.
const LEAD: &str = "This is a summary of the conversation so far. Go on from here.\n\n";

/// The most tokens that stay word for word when a conversation is compacted in the middle of a turn.
const KEEP: u64 = 20_000;

/// How many letters of a tool result go into a summary when the whole conversation is too long to sum up.
const SHORT: usize = 2_000;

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
    pub async fn compact<P: Provider, T: ToolExecutor>(
        &mut self,
        provider: &P,
        tools: &T,
        cancel: CancellationToken,
    ) -> CompactEnd {
        self.emit_status(MemberState::Thinking);
        let end = self.sum_up(provider, tools, &cancel, self.messages.len()).await;
        self.emit_status(MemberState::Idle);
        end
    }

    /// Compacts the conversation in the middle of a turn. The last messages stay word for word.
    pub(crate) async fn make_room<P: Provider, T: ToolExecutor>(
        &mut self,
        provider: &P,
        tools: &T,
        cancel: &CancellationToken,
    ) -> CompactEnd {
        // A model of unknown size may be too small to keep anything.
        let keep = provider.limits().compact_at.map_or(0, |limit| KEEP.min(limit / 4));
        let from = recent(&self.messages, keep);
        // So little would be won that the conversation would be full again at once.
        if estimate(&self.messages[..from]) < keep {
            return CompactEnd::Nothing;
        }
        self.sum_up(provider, tools, cancel, from).await
    }

    /// Puts a summary in the place of the messages before `from`.
    async fn sum_up<P: Provider, T: ToolExecutor>(
        &mut self,
        provider: &P,
        tools: &T,
        cancel: &CancellationToken,
        from: usize,
    ) -> CompactEnd {
        let replied = |message: &Message| matches!(message, Message::Model { .. });
        if !self.messages[..from].iter().any(replied) {
            return CompactEnd::Nothing;
        }
        let mut messages = self.messages.clone();
        messages.push(Message::User { text: ASK.to_owned() });
        let mut asked = self.ask_for_summary(provider, tools, cancel, messages.clone()).await;
        if let (_, StreamEnd::Failed { message, .. }) = &asked
            && is_too_long(message)
        {
            messages.iter_mut().for_each(shorten);
            asked = self.ask_for_summary(provider, tools, cancel, messages).await;
        }
        let summary = match asked {
            (_, StreamEnd::Stopped) => return CompactEnd::Stopped,
            (_, StreamEnd::Failed { message, .. }) => return CompactEnd::Failed(message),
            (reply, StreamEnd::Done) => reply.text.trim().to_owned(),
        };
        if summary.is_empty() {
            return CompactEnd::Failed("the model wrote no summary; nothing changed".to_owned());
        }
        let kept = self.messages.split_off(from);
        self.messages
            .retain(|message| matches!(message, Message::System { .. }));
        self.messages.push(summary_message(&summary));
        self.emit(Event::SessionCompacted {
            session_id: self.id.clone(),
            summary,
            kept: kept.len() as u64,
        });
        self.messages.extend(kept);
        self.counted = None;
        CompactEnd::Done
    }

    async fn ask_for_summary<P: Provider, T: ToolExecutor>(
        &mut self,
        provider: &P,
        tools: &T,
        cancel: &CancellationToken,
        messages: Vec<Message>,
    ) -> (Reply, StreamEnd) {
        let request = Request {
            session_id: self.id.clone(),
            message_id: self.next_message_id(),
            model: self.model.clone(),
            messages: readable(&messages, &provider.limits()),
            // Some providers refuse a conversation with tool calls when the tools are left out.
            tools: tools.specs(),
            effort: self.controls.effort(),
            limits: Limits::default(),
        };
        read_reply(provider.stream(request), cancel, |event| {
            // The summary is not a reply to the user, but it does cost.
            if matches!(event, Event::MessageDone { .. }) {
                self.emit(event);
            }
        })
        .await
    }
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

/// Cuts what a tool returned down to its beginning.
fn shorten(message: &mut Message) {
    if let Message::Tool {
        result: ToolResult::Ok { output },
        ..
    } = message
    {
        let text = output.to_string();
        if text.len() > SHORT {
            let start: String = text.chars().take(SHORT).collect();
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
