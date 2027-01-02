//! What the server says, and what it changes on the screen.

use ez_protocol::UiUpdate;

use crate::store::{AppState, TranscriptItem};

/// Takes in what the server says.
pub(super) fn apply_news(state: &mut AppState, update: UiUpdate) {
    match update {
        UiUpdate::Event(event) => state.apply_event(event),
        UiUpdate::Ask(id, ask) => {
            if let Some(view) = state.session_mut(&id) {
                view.pending_approval = Some(ask);
            }
        }
        UiUpdate::Answered(id) => {
            let now = state.tick_ms;
            if let Some(view) = state.session_mut(&id) {
                view.close_approval(now);
            }
        }
        UiUpdate::Queue(id, queue) => {
            if let Some(view) = state.session_mut(&id) {
                view.queued = queue;
            }
            if state.view.queued.is_empty() {
                state.queue_focus = None;
            }
        }
        UiUpdate::Mode(id, mode) => {
            if let Some(view) = state.session_mut(&id) {
                view.mode = mode;
            }
        }
        UiUpdate::Left(ids) => state.open_left(&ids),
        UiUpdate::Sessions(sessions) => {
            state.sessions = sessions;
            state.sessions_read = true;
        }
        UiUpdate::Changes(id, files) => {
            if let Some(view) = state.session_mut(&id) {
                view.changes.update(files);
            }
        }
        UiUpdate::ProjectFiles(id, files) => {
            if let Some(view) = state.session_mut(&id) {
                view.project_files = files;
            }
        }
        UiUpdate::GiveBack(id, text) => state.give_back(&id, text),
        UiUpdate::NoKey {
            session_id,
            provider,
            message,
        } => state.needs_key(session_id, &provider, message),
        UiUpdate::Forked(id) => state.open_session(&id),
        // The terminal looks after its keys and its list itself, and has no place for commits.
        UiUpdate::Settings(_)
        | UiUpdate::Commits(..)
        | UiUpdate::Spend(..)
        | UiUpdate::Doing(_)
        | UiUpdate::Usable(_)
        | UiUpdate::NoModelList(_)
        | UiUpdate::KeyChecked(..)
        | UiUpdate::Mcp(..)
        | UiUpdate::Hooks(..)
        | UiUpdate::SkillsOf(..)
        | UiUpdate::Crew(..)
        | UiUpdate::Looks(..)
        | UiUpdate::Widgets(..)
        | UiUpdate::KeySaved { .. } => {}
        UiUpdate::Branch(id, branch) => {
            if let Some(view) = state.session_mut(&id) {
                view.branch = branch;
            }
        }
        UiUpdate::RewindPoints(id, points) => {
            if let Some(view) = state.session_mut(&id) {
                view.rewind_points = points;
            }
        }
        UiUpdate::Skills(None, skills) => state.skills = skills,
        UiUpdate::Skills(Some(id), skills) => {
            if let Some(view) = state.session_mut(&id) {
                view.skills = Some(skills);
            }
        }
        UiUpdate::Models(list) => state.take_models(list),
        UiUpdate::Replay {
            session_id,
            events,
            standing,
        } => state.replay(&session_id, events, standing),
        UiUpdate::Notice(id, text) => {
            if let Some(view) = state.session_mut(&id) {
                view.transcript.push(TranscriptItem::note(text));
            }
        }
        UiUpdate::CloseTab(id) => state.close_unopened(&id),
        UiUpdate::Toast { text, sub, error } => state.toast = Some((text, sub, error)),
    }
}
