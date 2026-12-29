//! One reply from the model: its stream read to the end, or to the point it stopped.

use std::future::poll_fn;

use ez_models::{KeptReply, ToolCall};
use ez_protocol::{ErrorCause, Event, TokenUsage};
use futures_core::Stream;
use tokio_util::sync::CancellationToken;

/// What a reply held when its stream ended.
#[derive(Debug, Default)]
pub(crate) struct Reply {
    pub text: String,
    pub calls: Vec<ToolCall>,
    pub kept: Option<KeptReply>,
    /// How many tokens the conversation has with this reply, as the provider counted them.
    pub tokens: u64,
    /// What the reply cost, when the provider said.
    pub usage: Option<TokenUsage>,
}

impl Reply {
    /// True when nothing of the reply arrived, so asking again repeats nothing.
    pub(crate) fn is_empty(&self) -> bool {
        self.text.is_empty() && self.calls.is_empty()
    }
}

/// Why the stream ended.
#[derive(Debug)]
pub(crate) enum StreamEnd {
    Done,
    Stopped,
    Failed {
        message: String,
        retryable: bool,
        retry_after_ms: Option<u64>,
        cause: ErrorCause,
    },
}

/// Reads a reply, passing each event on as it arrives. A failure is returned and not passed on,
/// since only the turn knows whether it will try again.
pub(crate) async fn read_reply(
    stream: impl Stream<Item = Event> + Send,
    cancel: &CancellationToken,
    mut pass_on: impl FnMut(Event),
) -> (Reply, StreamEnd) {
    let mut stream = std::pin::pin!(stream);
    let mut reply = Reply::default();
    loop {
        let next = tokio::select! {
            biased;
            () = cancel.cancelled() => return (reply, StreamEnd::Stopped),
            next = poll_fn(|cx| stream.as_mut().poll_next(cx)) => next,
        };
        let Some(event) = next else {
            return (reply, StreamEnd::Done);
        };
        match &event {
            Event::MessageDelta { text, .. } => reply.text.push_str(text),
            Event::ToolCall {
                call_id, name, input, ..
            } => reply.calls.push(ToolCall {
                call_id: call_id.clone(),
                name: name.clone(),
                input: input.clone(),
            }),
            Event::ReplyKept {
                model, reply: whole, ..
            } => {
                reply.kept = Some(KeptReply {
                    model: model.clone(),
                    reply: whole.clone(),
                });
            }
            Event::MessageDone { usage, .. } => {
                reply.tokens = usage.input_tokens + usage.cache_read_tokens + usage.output_tokens;
                reply.usage = Some(*usage);
            }
            Event::SessionError {
                message,
                retryable,
                retry_after_ms,
                cause,
                ..
            } => {
                let end = StreamEnd::Failed {
                    message: message.clone(),
                    retryable: *retryable,
                    retry_after_ms: *retry_after_ms,
                    cause: *cause,
                };
                return (reply, end);
            }
            Event::SessionStarted { .. }
            | Event::MessageUser { .. }
            | Event::ThinkingDelta { .. }
            | Event::Status { .. }
            | Event::ToolResultEvent { .. }
            | Event::CodeErrors { .. }
            | Event::SessionRetrying { .. }
            | Event::TurnStopped { .. }
            | Event::SessionRewound { .. }
            | Event::SessionCompacted { .. }
            | Event::PlanChanged { .. }
            | Event::FilesChanged { .. }
            | Event::ModelSwitched { .. }
            | Event::ModelSteppedIn { .. } => {}
        }
        pass_on(event);
    }
}
