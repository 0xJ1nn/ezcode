//! The events a session publishes, one variant per state change on the wire.

use std::fmt;
use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error_cause::ErrorCause;
use crate::image::Image;
use crate::plan_mode::{Plan, PlanState};

/// The provider and model that produced a turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelId {
    /// The provider that serves the model, such as `openai`.
    pub provider: String,
    /// The model's identifier inside that provider.
    pub id: String,
}

impl fmt::Display for ModelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.provider, self.id)
    }
}

/// What one turn cost, in tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenUsage {
    /// Tokens the model read this turn, without those from the cache.
    pub input_tokens: u64,
    /// Tokens the model wrote this turn.
    pub output_tokens: u64,
    /// Input tokens the provider served from its prompt cache.
    pub cache_read_tokens: u64,
    /// How many of the input tokens the provider wrote to its cache, which some charge more for.
    #[serde(default)]
    pub cache_write_tokens: u64,
}

/// How a tool call ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum ToolResult {
    /// The tool ran, and this is what it returned.
    Ok {
        /// The tool's output, in the shape that tool defines.
        output: serde_json::Value,
    },
    /// The tool ran, and gave pictures beside its text.
    Pictures {
        /// Its text, with a line for each picture.
        text: String,
        /// The pictures, in order.
        images: Vec<Arc<Image>>,
    },
    /// The tool refused or failed, with what the reader needs to act on.
    Error {
        /// Why the call produced no result.
        message: String,
    },
}

/// What a session did to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// It was not there before.
    Added,
    /// Its content changed.
    Modified,
    /// It is gone.
    Deleted,
}

/// A file that differs from how the session found it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangedFile {
    /// Its path from the project's folder.
    pub path: String,
    /// What happened to it.
    pub kind: FileKind,
    /// How many lines were added.
    pub added: u64,
    /// How many lines were removed.
    pub removed: u64,
}

/// A mistake in the code, as a language server sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CodeError {
    /// The file, from the project's folder.
    pub path: String,
    /// The line, counted from 1.
    pub line: u32,
    /// The place in the line, counted from 1.
    pub column: u32,
    /// What is wrong.
    pub message: String,
}

/// What a crew member is doing, as the crew list shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MemberState {
    /// Waiting for work.
    Idle,
    /// The model is thinking.
    Thinking,
    /// A tool call is running.
    Tool,
    /// Waiting on the user.
    NeedsYou,
}

/// One state change in a session, the contract every surface renders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Event {
    /// A session opened in a working directory with its first model.
    #[serde(rename = "session.started")]
    SessionStarted {
        /// The session's identifier.
        session_id: String,
        /// The working directory the session runs in.
        cwd: String,
        /// The model the session starts with.
        model: ModelId,
        /// When the session opened, as an RFC 3339 timestamp.
        at: String,
    },
    /// The user sent a message.
    #[serde(rename = "message.user")]
    MessageUser {
        /// The session the message belongs to.
        session_id: String,
        /// The message's identifier.
        message_id: String,
        /// What the user wrote.
        text: String,
        /// The images the text names, in order.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        images: Vec<Arc<Image>>,
    },
    /// The model streamed another chunk of its thinking, which is not part of its reply.
    #[serde(rename = "thinking.delta")]
    ThinkingDelta {
        /// The session the thinking belongs to.
        session_id: String,
        /// The identifier of the reply the model is thinking about.
        message_id: String,
        /// The chunk, appended to the chunks before it.
        text: String,
    },
    /// The model streamed another chunk of its reply.
    #[serde(rename = "message.delta")]
    MessageDelta {
        /// The session the reply belongs to.
        session_id: String,
        /// The identifier shared by every chunk of this reply.
        message_id: String,
        /// The chunk, appended to the chunks before it.
        text: String,
    },
    /// The model finished its reply.
    #[serde(rename = "message.done")]
    MessageDone {
        /// The session the reply belongs to.
        session_id: String,
        /// The identifier the reply's chunks carried.
        message_id: String,
        /// What the reply cost.
        usage: TokenUsage,
        /// Whether the reply stopped at the token limit: its text is incomplete and its tool calls are left out.
        truncated: bool,
        /// The model that wrote it, when that is not the model of the session.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<ModelId>,
    },
    /// The reply in the provider's own form, for a provider that wants it back unchanged. Nobody shows it.
    #[serde(rename = "reply.kept")]
    ReplyKept {
        /// The session the reply belongs to.
        session_id: String,
        /// The identifier the reply's chunks carried.
        message_id: String,
        /// The model that wrote it, the only one it means anything to.
        model: ModelId,
        /// What to send back, in the shape of that provider's API.
        reply: serde_json::Value,
    },
    /// A crew member changed what it is doing.
    #[serde(rename = "status")]
    Status {
        /// The session the crew member works in.
        session_id: String,
        /// The crew member's role.
        member: String,
        /// What that role is doing now.
        state: MemberState,
    },
    /// The model asked for a tool.
    #[serde(rename = "tool.call")]
    ToolCall {
        /// The session the call belongs to.
        session_id: String,
        /// The identifier the result will carry.
        call_id: String,
        /// The tool's name.
        name: String,
        /// The arguments the model passed, in the tool's own shape.
        input: serde_json::Value,
    },
    /// A tool finished or failed.
    #[serde(rename = "tool.result")]
    ToolResultEvent {
        /// The session the call belongs to.
        session_id: String,
        /// The identifier the call carried.
        call_id: String,
        /// What the call produced.
        result: ToolResult,
    },
    /// The code was looked at after a change, and has errors.
    #[serde(rename = "code.errors")]
    CodeErrors {
        /// The session that changed it.
        session_id: String,
        /// The call that made the change. The model reads the errors with its result.
        call_id: String,
        /// What is wrong, the changed files first.
        errors: Vec<CodeError>,
        /// How many more there are.
        #[serde(default)]
        more: u64,
    },
    /// The model wrote a plan, or something became of one.
    #[serde(rename = "plan.changed")]
    PlanChanged {
        /// The session the plan is for.
        session_id: String,
        /// The plan's identifier: the call the model wrote it with.
        plan_id: String,
        /// What it says, whole each time.
        plan: Plan,
        /// What became of it.
        state: PlanState,
    },
    /// The session failed, and says whether another attempt may work.
    #[serde(rename = "session.error")]
    SessionError {
        /// The session that failed.
        session_id: String,
        /// What went wrong, in words the user can act on.
        message: String,
        /// Whether asking again may succeed.
        retryable: bool,
        /// How long the provider asked to wait before another try, when it said.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        retry_after_ms: Option<u64>,
        /// What stands in the way, so a surface can offer what helps.
        #[serde(default, skip_serializing_if = "ErrorCause::is_other")]
        cause: ErrorCause,
    },
    /// The provider dropped the request before replying, and it will be sent again.
    #[serde(rename = "session.retrying")]
    SessionRetrying {
        /// The session waiting to try again.
        session_id: String,
        /// What went wrong, in words the user can act on.
        message: String,
        /// Which try comes next, counting the first retry as 1.
        attempt: u32,
        /// How long the session waits before it, in milliseconds.
        wait_ms: u64,
    },
    /// The user stopped the turn. Every tool call it had made has a result before this.
    #[serde(rename = "turn.stopped")]
    TurnStopped {
        /// The session whose turn stopped.
        session_id: String,
    },
    /// The session went back to the end of an earlier turn. What came after stays in the log.
    #[serde(rename = "session.rewound")]
    SessionRewound {
        /// The session that went back.
        session_id: String,
        /// The last turn that still counts; 0 is the start of the session.
        turn: u64,
        /// The first message that no longer counts.
        message_id: String,
        /// Files put back as they were.
        restored: Vec<String>,
        /// Files left alone because they changed outside the session.
        kept: Vec<String>,
    },
    /// The conversation so far was replaced by a summary of it.
    #[serde(rename = "session.compacted")]
    SessionCompacted {
        /// The session that was compacted.
        session_id: String,
        /// What the model now knows of the conversation.
        summary: String,
        /// How many of the last messages it still has word for word, after the summary.
        #[serde(default)]
        kept: u64,
        /// The newest prompt kept word for word before those last messages, when it was not among them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt: Option<String>,
        /// Images that belonged to that kept prompt.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        prompt_images: Vec<Arc<Image>>,
    },
    /// The session talks to another model from its next request on.
    #[serde(rename = "model.switched")]
    ModelSwitched {
        /// The session that switched.
        session_id: String,
        /// The model it talks to now.
        model: ModelId,
    },
    /// A model did not answer, and another one does its work. The model of the session stays the same.
    #[serde(rename = "model.stepped_in")]
    ModelSteppedIn {
        /// The session it works for.
        session_id: String,
        /// The model that does the work now.
        model: ModelId,
        /// The model that did not answer.
        instead_of: ModelId,
        /// Why it did not, in words the user can act on.
        reason: String,
    },
    /// The files the session changed, all of them, each time one changes.
    #[serde(rename = "files.changed")]
    FilesChanged {
        /// The session that changed them.
        session_id: String,
        /// Every file that differs from how the session found it.
        files: Vec<ChangedFile>,
    },
}

impl Event {
    /// The session the event belongs to.
    pub fn session_id(&self) -> &str {
        match self {
            Self::SessionStarted { session_id, .. }
            | Self::MessageUser { session_id, .. }
            | Self::ThinkingDelta { session_id, .. }
            | Self::MessageDelta { session_id, .. }
            | Self::MessageDone { session_id, .. }
            | Self::ReplyKept { session_id, .. }
            | Self::Status { session_id, .. }
            | Self::ToolCall { session_id, .. }
            | Self::ToolResultEvent { session_id, .. }
            | Self::CodeErrors { session_id, .. }
            | Self::PlanChanged { session_id, .. }
            | Self::SessionError { session_id, .. }
            | Self::SessionRetrying { session_id, .. }
            | Self::TurnStopped { session_id, .. }
            | Self::SessionRewound { session_id, .. }
            | Self::SessionCompacted { session_id, .. }
            | Self::ModelSwitched { session_id, .. }
            | Self::ModelSteppedIn { session_id, .. }
            | Self::FilesChanged { session_id, .. } => session_id,
        }
    }
}

#[cfg(test)]
mod tests;
