//! What the window shows of a session, as plain data: its line in the list, and its conversation.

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
    /// The project, or what it waits for.
    pub below: String,
    /// How long ago something happened.
    pub ago: String,
    /// Where it stands.
    pub standing: Standing,
}

/// A stretch of text in one look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    /// Text.
    Plain(String),
    /// Text that stands out.
    Strong(String),
    /// Code.
    Code(String),
}

/// A block of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// A paragraph.
    Text(Vec<Run>),
    /// A list.
    List(Vec<Vec<Run>>),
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

/// What a step came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to add.
    Plain,
    /// Lines added and removed.
    Lines(u32, u32),
    /// What went wrong, in a word or two.
    Failed(String),
    /// It goes on.
    Running,
}

/// Something the session did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Who did it.
    pub role: Role,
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
    },
    /// What ez wrote.
    Answer(Vec<Block>),
    /// What was done, under one line that opens and closes.
    Steps {
        /// The line.
        head: String,
        /// The steps.
        steps: Vec<Step>,
        /// Whether they show.
        open: bool,
    },
    /// The files that changed.
    Files(Vec<Changed>),
}

/// The settings a message is sent with, as the prompt box names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
    /// What the session may do.
    pub mode: String,
    /// Who works on it.
    pub crew: String,
    /// The model.
    pub model: String,
    /// Who serves the model.
    pub provider: String,
    /// The name of the effort.
    pub effort: String,
    /// Which of the model's levels that is, from one, and how many it has.
    pub level: (u8, u8),
}

impl Choices {
    /// Whether the effort is the model's highest.
    pub(crate) fn at_the_top(&self) -> bool {
        self.level.0 == self.level.1
    }
}
