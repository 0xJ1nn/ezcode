//! Session widget auto-selection: pinned widgets first, then zero-cost rule-driven cards.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::manifest::{LoadedWidget, WidgetPlace};

/// Identifier for a built-in or custom widget card in the side panel.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WidgetId {
    /// Built-in card (`changes`, `todo`, `tests`, `server`, `pr`, `crew`, `spend`, `context`).
    Builtin(String),
    /// User or project widget by slug.
    Custom(String),
}

/// Live signals from the active session used to decide which contextual widgets appear.
#[derive(Debug, Clone, Default)]
pub struct SessionSignals {
    /// True once at least one file changed in the session.
    pub has_changes: bool,
    /// True once a plan or todo list exists.
    pub has_plan: bool,
    /// True once tests ran during the session.
    pub tests_ran: bool,
    /// True when a local background dev server is running.
    pub has_local_server: bool,
    /// True when the current branch has an open pull request.
    pub has_pull_request: bool,
    /// True when crew members are active on the project.
    pub has_active_crew: bool,
}

/// Computes the ordered list of widgets for a session without calling any model.
///
/// Order:
/// 1. User-pinned widgets in their exact order (never moved or hidden).
/// 2. Contextual session widgets triggered by `signals`.
/// 3. Project widgets whose `fits_file` exists in `project_root`.
///
/// Any non-pinned widget in `dismissed` is omitted.
pub fn select_widgets(
    pinned: &[WidgetId],
    signals: &SessionSignals,
    project_widgets: &[LoadedWidget],
    project_root: Option<&Path>,
    dismissed: &BTreeSet<WidgetId>,
) -> Vec<WidgetId> {
    let mut chosen = Vec::new();
    let mut seen = BTreeSet::new();
    for id in pinned {
        if seen.insert(id.clone()) {
            chosen.push(id.clone());
        }
    }
    let mut push_contextual = |id: WidgetId| {
        if !dismissed.contains(&id) && seen.insert(id.clone()) {
            chosen.push(id);
        }
    };
    if signals.has_changes {
        push_contextual(WidgetId::Builtin("changes".to_owned()));
    }
    if signals.has_plan {
        push_contextual(WidgetId::Builtin("todo".to_owned()));
    }
    if signals.tests_ran {
        push_contextual(WidgetId::Builtin("tests".to_owned()));
    }
    if signals.has_local_server {
        push_contextual(WidgetId::Builtin("server".to_owned()));
    }
    if signals.has_pull_request {
        push_contextual(WidgetId::Builtin("pr".to_owned()));
    }
    if signals.has_active_crew {
        push_contextual(WidgetId::Builtin("crew".to_owned()));
    }
    for widget in project_widgets {
        if widget.place == WidgetPlace::Pinned {
            continue;
        }
        let fits = match (&widget.manifest.fits_file, project_root) {
            (Some(file), Some(root)) => root.join(file).exists(),
            (None, _) => true,
            (Some(_), None) => false,
        };
        if fits {
            push_contextual(WidgetId::Custom(widget.slug.clone()));
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{SessionSignals, WidgetId, select_widgets};

    #[test]
    fn pinned_stay_first_and_dismissed_stay_away() {
        let pinned = vec![WidgetId::Builtin("spend".to_owned())];
        let signals = SessionSignals {
            has_changes: true,
            has_plan: true,
            tests_ran: true,
            ..SessionSignals::default()
        };
        let dismissed = BTreeSet::from([WidgetId::Builtin("tests".to_owned())]);
        let selected = select_widgets(&pinned, &signals, &[], None, &dismissed);
        assert_eq!(
            selected,
            vec![
                WidgetId::Builtin("spend".to_owned()),
                WidgetId::Builtin("changes".to_owned()),
                WidgetId::Builtin("todo".to_owned()),
            ]
        );
    }
}
