//! Proactive background compaction: prepares a summary ahead of time so hitting the context limit swaps sub-second.

use ez_models::{Limits, Message, Request, ToolSpec, is_too_long};
use ez_protocol::{ModelId, ModelName, ToolResult};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::compact::{ASK, KEEP, SHORT, compact_split, shorten_messages};
use crate::images::readable;
use crate::reply::{StreamEnd, read_reply};
use crate::routes::Asked;
use crate::session::Session;
use crate::turn::ToolExecutor;

/// Percentage of `compact_at` at which background summary preparation starts.
const PREWARM_PERCENT: u64 = 75;

/// A background summary prepared against a fixed prefix of `Session::messages`.
struct Active {
    cancel: CancellationToken,
    tail_from: usize,
    prompt_range: Option<std::ops::Range<usize>>,
    digest: u64,
    handle: JoinHandle<Option<String>>,
}

/// Manages at most one in-flight background summary for a session.
#[derive(Default)]
pub(crate) struct PreCompact {
    active: Option<Active>,
}

impl PreCompact {
    /// Cancels and drops any prepared or in-flight background summary.
    pub(crate) fn clear(&mut self) {
        if let Some(active) = self.active.take() {
            active.cancel.cancel();
            active.handle.abort();
        }
    }

    /// True if a background summary is already running or ready.
    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }
}

impl Drop for PreCompact {
    fn drop(&mut self) {
        self.clear();
    }
}

impl Session {
    /// Starts preparing a background summary once the conversation crosses 75% of `compact_at`.
    pub(crate) fn maybe_precompact<T: ToolExecutor>(&mut self, asked: &Asked<'_>, tools: &T) {
        if self.precompact.is_active() {
            return;
        }
        let Some(limit) = asked.limits().compact_at else {
            return;
        };
        let threshold = limit.saturating_mul(PREWARM_PERCENT) / 100;
        let used = self.estimated_tokens();
        if used < threshold || used >= limit {
            return;
        }
        let Some(source) = self.routes.source.clone() else {
            return;
        };
        let keep = KEEP.min(limit / 4);
        let Some(split) = compact_split(&self.messages, keep) else {
            return;
        };
        let target_model = self
            .routes
            .models
            .summary
            .as_ref()
            .map(|ModelName(model)| model.clone())
            .unwrap_or_else(|| asked.model.clone());
        let snapshot = self.messages.clone();
        let digest = prefix_digest(&snapshot, split.tail_from, split.prompt.as_ref());
        let cancel = CancellationToken::new();
        let child_cancel = cancel.clone();
        let job = BgSummaryJob {
            source,
            model: target_model,
            session_id: self.id.clone(),
            message_id: self.next_message_id(),
            messages: snapshot,
            tools: tools.specs(),
            effort: self.controls.effort(),
            cancel: child_cancel,
        };
        let handle = tokio::spawn(run_bg_summary(job));
        self.precompact.active = Some(Active {
            cancel,
            tail_from: split.tail_from,
            prompt_range: split.prompt,
            digest,
            handle,
        });
    }

    /// Consumes a matching finished background summary if available, returning its summary and original split.
    pub(crate) async fn take_precompacted(
        &mut self,
        cancel: &CancellationToken,
    ) -> Option<(String, usize, Option<std::ops::Range<usize>>)> {
        let active = self.precompact.active.take()?;
        if active.tail_from > self.messages.len() {
            active.cancel.cancel();
            active.handle.abort();
            return None;
        }
        let current = prefix_digest(&self.messages, active.tail_from, active.prompt_range.as_ref());
        if current != active.digest {
            active.cancel.cancel();
            active.handle.abort();
            return None;
        }
        let mut handle = active.handle;
        let result = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                active.cancel.cancel();
                handle.abort();
                return None;
            }
            joined = &mut handle => joined.ok().flatten(),
        };
        result.map(|summary| (summary, active.tail_from, active.prompt_range))
    }
}

struct BgSummaryJob {
    source: std::sync::Arc<dyn crate::routes::ModelSource>,
    model: ModelId,
    session_id: String,
    message_id: String,
    messages: Vec<Message>,
    tools: Vec<ToolSpec>,
    effort: ez_protocol::Effort,
    cancel: CancellationToken,
}

async fn run_bg_summary(mut job: BgSummaryJob) -> Option<String> {
    let provider = job.source.connect(&job.model).await.ok()?;
    let limits = provider.limits_any();
    job.messages.push(Message::User { text: ASK.to_owned() });
    let offered = if limits.supports_tools == Some(false) {
        Vec::new()
    } else {
        job.tools
    };
    let request = Request {
        session_id: job.session_id.clone(),
        message_id: job.message_id.clone(),
        model: job.model.clone(),
        messages: readable(&job.messages, &limits),
        tools: offered.clone(),
        effort: job.effort,
        limits: Limits::default(),
    };
    let mut answer = read_reply(provider.stream_any(request), &job.cancel, |_| {}).await;
    if let (_, StreamEnd::Failed { message, .. }) = &answer
        && is_too_long(message)
    {
        shorten_messages(&mut job.messages, SHORT);
        let retry = Request {
            session_id: job.session_id,
            message_id: job.message_id,
            model: job.model,
            messages: readable(&job.messages, &limits),
            tools: offered,
            effort: job.effort,
            limits: Limits::default(),
        };
        answer = read_reply(provider.stream_any(retry), &job.cancel, |_| {}).await;
    }
    match answer {
        (reply, StreamEnd::Done) => {
            let text = reply.text.trim().to_owned();
            (!text.is_empty()).then_some(text)
        }
        _ => None,
    }
}

/// Deterministic FNV-1a digest of the messages that a summary replaces.
fn prefix_digest(messages: &[Message], tail_from: usize, prompt: Option<&std::ops::Range<usize>>) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let feed = |hash: &mut u64, bytes: &[u8]| {
        for &byte in bytes {
            *hash ^= u64::from(byte);
            *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let kept = |index: usize| prompt.is_some_and(|range| range.contains(&index)) || index >= tail_from;
    for (index, message) in messages.iter().enumerate() {
        if kept(index) {
            continue;
        }
        feed(&mut hash, &(index as u64).to_le_bytes());
        match message {
            Message::System { text } => {
                feed(&mut hash, b"S");
                feed(&mut hash, text.as_bytes());
            }
            Message::User { text } => {
                feed(&mut hash, b"U");
                feed(&mut hash, text.as_bytes());
            }
            Message::Image(image) => {
                feed(&mut hash, b"I");
                feed(&mut hash, &(image.data.len() as u64).to_le_bytes());
            }
            Message::Model { text, calls, .. } => {
                feed(&mut hash, b"M");
                feed(&mut hash, text.as_bytes());
                for call in calls {
                    feed(&mut hash, call.call_id.as_bytes());
                    feed(&mut hash, call.name.as_bytes());
                }
            }
            Message::Tool { call_id, result } => {
                feed(&mut hash, b"T");
                feed(&mut hash, call_id.as_bytes());
                match result {
                    ToolResult::Ok { output } => feed(&mut hash, output.to_string().as_bytes()),
                    ToolResult::Pictures { text, .. } | ToolResult::Error { message: text } => {
                        feed(&mut hash, text.as_bytes());
                    }
                }
            }
        }
    }
    hash
}
