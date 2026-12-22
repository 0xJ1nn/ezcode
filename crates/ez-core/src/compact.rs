//! Compacting: the model sums up the conversation, and goes on from the summary.

use ez_models::{Limits, Message, Provider, Request};
use ez_protocol::{Event, MemberState};
use tokio_util::sync::CancellationToken;

use crate::reply::{StreamEnd, read_reply};
use crate::session::Session;
use crate::turn::ToolExecutor;

const ASK: &str = "Sum up this conversation so the work can go on from your summary alone. Do not call tools. \
Write what the user asked for, in their words where they matter; what was decided and why; \
which files were read, changed or created, and what is in them that matters now; commands that work; \
errors met and how they were solved; and exactly what is left to do next.";

/// What the model is told before a summary, so it reads it as the past and not as a request.
const LEAD: &str = "This is a summary of the conversation so far. Go on from here.\n\n";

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
        if !self
            .messages
            .iter()
            .any(|message| matches!(message, Message::Model { .. }))
        {
            return CompactEnd::Nothing;
        }
        self.emit_status(MemberState::Thinking);
        let mut messages = self.messages.clone();
        messages.push(Message::User { text: ASK.to_owned() });
        let request = Request {
            session_id: self.id.clone(),
            message_id: self.next_message_id(),
            model: self.model.clone(),
            messages,
            // Some providers refuse a conversation with tool calls when the tools are left out.
            tools: tools.specs(),
            effort: self.controls.effort(),
            limits: Limits::default(),
        };
        let (reply, end) = read_reply(provider.stream(request), &cancel, |event| {
            // The summary is not a reply to the user, but it does cost.
            if matches!(event, Event::MessageDone { .. }) {
                self.emit(event);
            }
        })
        .await;
        if let Some(usage) = reply.usage {
            self.count(usage);
        }
        let end = match end {
            StreamEnd::Stopped => CompactEnd::Stopped,
            StreamEnd::Failed { message, .. } => CompactEnd::Failed(message),
            StreamEnd::Done if reply.text.trim().is_empty() => {
                CompactEnd::Failed("the model wrote no summary; nothing changed".to_owned())
            }
            StreamEnd::Done => {
                let summary = reply.text.trim().to_owned();
                self.messages
                    .retain(|message| matches!(message, Message::System { .. }));
                self.messages.push(summary_message(&summary));
                self.emit(Event::SessionCompacted {
                    session_id: self.id.clone(),
                    summary,
                });
                CompactEnd::Done
            }
        };
        self.emit_status(MemberState::Idle);
        end
    }
}

/// The summary as the model reads it, live and after a resume.
pub(crate) fn summary_message(summary: &str) -> Message {
    Message::User {
        text: format!("{LEAD}{summary}"),
    }
}
