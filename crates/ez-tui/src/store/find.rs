//! Looking for text in the session.

use crate::store::{AppState, TranscriptItem};

/// The open search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Find {
    /// What is looked for.
    pub query: String,
    /// The match gone to, in the order of the transcript. `None` until one is picked by drawing.
    pub at: Option<usize>,
    /// How many there are, from the last frame.
    pub count: usize,
    /// Whether the next frame brings the match into sight.
    pub follow: bool,
}

impl AppState {
    /// Changes what is looked for, and opens every folded text that holds it.
    pub fn find_for(&mut self, change: impl FnOnce(&mut String)) {
        let Some(find) = &mut self.find else {
            return;
        };
        change(&mut find.query);
        find.at = None;
        find.follow = true;
        let query = find.query.to_lowercase();
        // One letter is in every text; opening them all would only be noise.
        if query.chars().count() < 2 {
            return;
        }
        let mut group_first: Option<String> = None;
        for item in &mut self.view.transcript {
            match item {
                TranscriptItem::Tool {
                    call_id,
                    arg,
                    output,
                    open,
                    ..
                } => {
                    let first = group_first.get_or_insert_with(|| call_id.clone());
                    let hit = arg.to_lowercase().contains(&query)
                        || output
                            .as_deref()
                            .is_some_and(|text| text.to_lowercase().contains(&query));
                    if hit {
                        self.view.open_groups.insert(first.clone());
                        *open = true;
                    }
                }
                TranscriptItem::Thinking { text, open, .. } => {
                    group_first = None;
                    if !*open && text.to_lowercase().contains(&query) {
                        *open = true;
                    }
                }
                _ => group_first = None,
            }
        }
    }

    /// Goes to the next match, or the one before, and round at the ends.
    pub fn find_step(&mut self, forward: bool) {
        let Some(find) = self.find.as_mut().filter(|find| find.count > 0) else {
            return;
        };
        let at = find.at.unwrap_or(0).min(find.count - 1);
        let step = if forward { 1 } else { find.count - 1 };
        find.at = Some((at + step) % find.count);
        find.follow = true;
    }
}
