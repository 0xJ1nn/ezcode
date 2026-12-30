//! What the window shows of a session, as plain data: its line in the list, and its conversation.

use ez_client::reading::TodoItem;
use ez_protocol::{Effort, ErrorCause, PermissionMode, Plan, PlanState};

/// Where a session stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// It waits for an answer.
    NeedsYou,
    /// It works.
    Working,
    /// Its work can be looked at.
    Ready,
    /// It is finished.
    Done,
}

/// Every standing, in the order of the list.
pub const STANDINGS: [Standing; 4] = [Standing::NeedsYou, Standing::Working, Standing::Ready, Standing::Done];

impl Standing {
    /// The heading of these sessions.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::NeedsYou => "Needs you",
            Self::Working => "Working",
            Self::Ready => "Ready to review",
            Self::Done => "Done",
        }
    }
}

/// A session in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Its id.
    pub id: String,
    /// What it is about.
    pub title: String,
    /// The project it works in.
    pub project: String,
    /// What it waits for, while it does.
    pub waits: Option<String>,
    /// How long ago something happened.
    pub ago: String,
    /// Where it stands.
    pub standing: Standing,
}

/// A stretch of text in one look.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Run {
    /// Text.
    Plain(String),
    /// Text that stands out.
    Strong(String),
    /// Code.
    Code(String),
}

/// A block of an answer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Block {
    /// A paragraph.
    Text(Vec<Run>),
    /// A list.
    List(Vec<Point>),
    /// A heading.
    Heading(Vec<Run>),
    /// Something quoted.
    Quote(Vec<Run>),
    /// Lines of code.
    Code {
        /// The file they are from, or their language.
        title: String,
        /// The lines.
        lines: String,
    },
    /// Rows of cells, the first of them the head.
    Table(Vec<Vec<Vec<Run>>>),
    /// A line across.
    Rule,
}

/// One entry of a list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Point {
    /// How deep it lies, from zero.
    pub depth: usize,
    /// Its number or its box. Without one it has a dot.
    pub marker: Option<String>,
    /// What it says.
    pub words: Vec<Run>,
}

/// Who did a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Reads the project.
    Scout,
    /// Writes the change.
    Builder,
    /// Tries it.
    Tester,
    /// Reads the change.
    Reviewer,
}

/// What a step is, for the sign in front of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Work of a crew member.
    Crew(Role),
    /// It read a file.
    Read,
    /// It searched the project.
    Search,
    /// It changed a file.
    Change,
    /// It ran a command.
    Command,
    /// It went to the web.
    Web,
    /// It wrote down what is to be done.
    Plan,
    /// It used something else.
    Other,
}

/// What a step came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to add.
    Plain,
    /// Lines added and removed.
    Lines(u32, u32),
    /// It went wrong.
    Failed {
        /// In a word or two.
        what: String,
        /// The reason, when there is more to say.
        why: String,
    },
    /// It goes on, since this moment of the window's clock when that is known.
    Running(Option<Seconds>),
}

/// What a line about the session is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// Another model goes on.
    Model,
    /// The session went back.
    Back,
    /// Something was summarized.
    Summary,
    /// The work was stopped.
    Stop,
    /// A plan is built in this mode.
    Mode,
}

/// A moment of the window's clock, in whole seconds.
pub type Seconds = i64;

/// Something the session did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// What kind of step it is.
    pub kind: Kind,
    /// The call it stands for, when it is one.
    pub call: String,
    /// What it was.
    pub what: String,
    /// More about it.
    pub more: String,
    /// How long it took.
    pub took: String,
    /// What it came to.
    pub outcome: Outcome,
}

/// A file the session changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    /// Its path in the project.
    pub path: String,
    /// Lines added.
    pub added: u32,
    /// Lines removed.
    pub removed: u32,
    /// Whether the session made it.
    pub is_new: bool,
}

/// One part of a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// What you wrote.
    You {
        /// What you wrote.
        words: String,
        /// What became of it, while that is worth saying.
        note: Option<&'static str>,
        /// The id of the message, once it has one.
        id: String,
    },
    /// What ez wrote.
    Answer(Vec<Block>),
    /// What was done, under one line that opens and closes.
    Steps {
        /// How long it took, once it is over and that is known.
        took: Option<String>,
        /// Since when it goes on.
        since: Option<Seconds>,
        /// The steps.
        steps: Vec<Step>,
        /// Whether they show.
        open: bool,
    },
    /// The files that changed.
    Files(Vec<Changed>),
    /// A line about the session itself.
    Note(Option<Sign>, String),
    /// A plan, and what became of it.
    Plan(Planned),
    /// A plan is built from here on.
    Building {
        /// The mode it is built in.
        mode: PermissionMode,
        /// The id of the message that told the model.
        id: String,
    },
    /// Something went wrong.
    Trouble(Trouble),
}

/// A plan as it stands in the conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// Its id.
    pub id: String,
    /// What it says.
    pub plan: Plan,
    /// What became of it.
    pub state: PlanState,
    /// Its steps as things to do, once it is accepted.
    pub todo: Vec<TodoItem>,
    /// Whether all of it shows after it was accepted.
    pub whole: bool,
}

/// The wait before a provider is asked again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Again {
    /// The id of the provider.
    pub provider: Option<String>,
    /// Whether it did answer, and only said that it cannot now.
    pub answered: bool,
    /// How many seconds the whole wait takes.
    pub wait: Seconds,
    /// When it ends.
    pub until: Seconds,
}

/// What went wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    /// What happened, in words.
    pub words: String,
    /// What stands in the way.
    pub cause: ErrorCause,
    /// The id of the provider the session talked to.
    pub provider: Option<String>,
    /// Whether a key helps, until one is given.
    pub wants_key: bool,
    /// Whether it can be tried again.
    pub again: bool,
}

/// A question that waits for an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// Its number, to answer it by.
    pub number: u64,
    /// What it asks.
    pub title: String,
    /// More about it.
    pub detail: String,
    /// Whether the same may be allowed until the message is done. It may not after reading from the web.
    pub always: bool,
}

/// The settings a message is sent with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
    /// What the session may do.
    pub mode: PermissionMode,
    /// Who works on it, once there is a crew to choose.
    pub crew: Option<String>,
    /// The name of the model. Empty until one is chosen.
    pub model: String,
    /// Who serves the model.
    pub provider: String,
    /// How hard the model is asked to think.
    pub effort: Effort,
    /// The levels the model has, from the least to the most.
    pub levels: Vec<Effort>,
}

impl Choices {
    /// The level the model thinks at: what was asked for, or the next one up it knows, or its highest.
    #[must_use]
    pub fn level(&self) -> Option<Effort> {
        let near = self.levels.iter().find(|level| **level >= self.effort);
        near.or(self.levels.last()).copied()
    }

    /// The place of that level among them, from zero.
    #[must_use]
    pub fn place(&self) -> usize {
        let level = self.level();
        self.levels.iter().position(|one| Some(*one) == level).unwrap_or(0)
    }

    /// Whether the effort is the model's highest.
    #[must_use]
    pub fn at_the_top(&self) -> bool {
        !self.levels.is_empty() && self.place() + 1 == self.levels.len()
    }
}
