//! Group chats, four-phase structured meetings, and fresh-context peer reviews.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Who responds when a message lands in a group chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnPolicy {
    /// Default: each member reads it and either replies, marks agreement, or stays quiet.
    #[default]
    HasSomethingToAdd,
    /// Only `@name`, `@role`, or `#tag` recipients wake up; others receive it as context.
    Mentioned,
    /// Each member replies once in list order.
    InTurn,
}

/// A persistent multi-member chat room with its own transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupChat {
    /// Unique chat slug.
    pub id: String,
    /// Display title.
    pub title: String,
    /// One-line purpose.
    pub purpose: String,
    /// Participating member slugs.
    pub members: Vec<String>,
    /// Tags whose members automatically join.
    pub tags: Vec<String>,
    /// Reply policy.
    pub policy: TurnPolicy,
    /// Whether members may talk while the user is away.
    pub without_user: bool,
}

/// The four structured phases of a crew meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeetingPhase {
    /// Step 1: every participant writes its view without seeing the others.
    Alone,
    /// Step 2: the chair highlights disagreements and participants discuss only those.
    Differences,
    /// Step 3: the chair records the decision (or escalates to the user on disagreement).
    Decision,
    /// Step 4: concrete action items with one owner each; starts sessions only when approved.
    ActionItems,
}

/// One action item produced at the end of a meeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionItem {
    /// Single owner slug.
    pub owner: String,
    /// Task description.
    pub task: String,
}

/// Final structured outcome of a meeting, saved as a markdown note in the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingResult {
    /// Final decision text.
    pub decision: String,
    /// Reasoning summary.
    pub reasons: Vec<String>,
    /// Dissenting views if any.
    pub dissent: Vec<String>,
    /// Owned follow-up tasks.
    pub action_items: Vec<ActionItem>,
    /// Whether the user must break a tie or approve.
    pub needs_user: bool,
}

/// A structured meeting built around one question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meeting {
    /// Unique identifier.
    pub id: String,
    /// The single question being decided.
    pub question: String,
    /// Participating member slugs.
    pub members: Vec<String>,
    /// Chair slug (leads steps 2–3, gains no extra permissions).
    pub chair: String,
    /// Current phase.
    pub phase: MeetingPhase,
    /// Blind views collected in Phase 1, keyed by member slug.
    pub blind_views: BTreeMap<String, String>,
    /// Optional final result.
    pub result: Option<MeetingResult>,
}

impl Meeting {
    /// Starts a new meeting in Phase 1 (`Alone`).
    pub fn start(id: impl Into<String>, question: impl Into<String>, members: Vec<String>, chair: String) -> Self {
        Self {
            id: id.into(),
            question: question.into(),
            members,
            chair,
            phase: MeetingPhase::Alone,
            blind_views: BTreeMap::new(),
            result: None,
        }
    }

    /// Records one blind view in Phase 1 and advances to `Differences` once every member has submitted.
    pub fn submit_view(&mut self, member: impl Into<String>, view: impl Into<String>) {
        self.blind_views.insert(member.into(), view.into());
        if self.phase == MeetingPhase::Alone && self.members.iter().all(|m| self.blind_views.contains_key(m)) {
            self.phase = MeetingPhase::Differences;
        }
    }

    /// Renders the meeting outcome as a Markdown note for the vault.
    pub fn to_vault_markdown(&self) -> String {
        let mut out = format!("# {}\n\n", self.question);
        if let Some(res) = &self.result {
            out.push_str(&format!("## Decision\n\n{}\n\n", res.decision));
            if !res.reasons.is_empty() {
                out.push_str("## Reasons\n\n");
                for reason in &res.reasons {
                    out.push_str(&format!("- {reason}\n"));
                }
                out.push('\n');
            }
            if !res.dissent.is_empty() {
                out.push_str("## Other views\n\n");
                for item in &res.dissent {
                    out.push_str(&format!("- {item}\n"));
                }
                out.push('\n');
            }
            if !res.action_items.is_empty() {
                out.push_str("## Action items\n\n");
                for item in &res.action_items {
                    out.push_str(&format!("- [ ] @{}: {}\n", item.owner, item.task));
                }
                out.push('\n');
            }
        }
        out
    }
}

/// Verdict returned by a fresh-context peer review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewVerdict {
    /// Looks good (grants no merge or publish rights on its own).
    Good,
    /// Needs changes before proceeding.
    ChangeThis,
    /// Informational remark.
    Remark,
}

/// One file-and-line finding from a peer review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFinding {
    /// Severity / verdict for this finding.
    pub verdict: ReviewVerdict,
    /// Relative file path.
    pub file: String,
    /// 1-based line number, if applicable.
    pub line: Option<u32>,
    /// Short concrete explanation.
    pub note: String,
}

/// A fresh-context peer review request attached to a specific file-state digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRequest {
    /// Author member or session slug.
    pub author: String,
    /// Reviewer member slug (may equal `author`, shown as self-review).
    pub reviewer: String,
    /// Task summary being verified.
    pub task: String,
    /// Digest of the changed files; if files change afterward, the review is marked stale.
    pub files_digest: String,
    /// Test command output summary.
    pub test_summary: String,
    /// Findings returned by the reviewer.
    pub findings: Vec<ReviewFinding>,
}

impl ReviewRequest {
    /// True when the reviewer is checking its own work.
    pub fn is_self_review(&self) -> bool {
        self.author == self.reviewer
    }

    /// True when the files have changed since this review was written.
    pub fn is_stale(&self, current_digest: &str) -> bool {
        self.files_digest != current_digest
    }
}

#[cfg(test)]
mod tests {
    use super::{Meeting, MeetingPhase, ReviewRequest};

    #[test]
    fn meeting_advances_after_all_blind_views() {
        let mut meeting = Meeting::start(
            "m-1",
            "Where do jobs live?",
            vec!["iris".to_owned(), "otto".to_owned()],
            "iris".to_owned(),
        );
        assert_eq!(meeting.phase, MeetingPhase::Alone);
        meeting.submit_view("iris", "In ez-tools");
        assert_eq!(meeting.phase, MeetingPhase::Alone);
        meeting.submit_view("otto", "In ez-tools with JobStore");
        assert_eq!(meeting.phase, MeetingPhase::Differences);
    }

    #[test]
    fn review_flags_self_review_and_stale_digest() {
        let req = ReviewRequest {
            author: "otto".to_owned(),
            reviewer: "otto".to_owned(),
            task: "check retry".to_owned(),
            files_digest: "abc123".to_owned(),
            test_summary: "42 passed".to_owned(),
            findings: Vec::new(),
        };
        assert!(req.is_self_review());
        assert!(!req.is_stale("abc123"));
        assert!(req.is_stale("def456"));
    }
}
