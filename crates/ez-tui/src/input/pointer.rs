//! Clicks and the wheel.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ez_protocol::{FileDiff, MemberState, SessionAction, UiAction, WhileWorking};

use crate::commands::{COMMANDS, CommandId, find_slash};
use crate::input::actions::{activate_model_selection, activate_rewind, toggle_setting};
use crate::input::connect::open_docs;
use crate::input::diff::handle_diff_click;
use crate::input::leaving::handle_escape;
use crate::input::{answers, handle_enter, handle_key};
use crate::markdown::nth_code;
use crate::modes::{self, MODES};
use crate::prompt::files;
use crate::store::setup::LOOKS;
use crate::store::{AppState, Screen, Send, SessionView, SetupRow, TranscriptItem};

/// Handles one crossterm mouse event using registered click targets and wheel scroll.
pub fn handle_mouse(state: &mut AppState, mouse: MouseEvent) {
    if !state.mouse_enabled {
        return;
    }
    let transcript =
        state.screen == Screen::Session && (!state.view.transcript.is_empty() || state.view.pending_approval.is_some());
    match mouse.kind {
        MouseEventKind::ScrollUp if state.screen == Screen::Diff => state.scroll_changes(-3),
        MouseEventKind::ScrollDown if state.screen == Screen::Diff => state.scroll_changes(3),
        MouseEventKind::ScrollUp if state.screen == Screen::Usage => {
            state.page_scroll = state.page_scroll.saturating_sub(3)
        }
        MouseEventKind::ScrollDown if state.screen == Screen::Usage => {
            state.page_scroll = state.page_scroll.saturating_add(3)
        }
        MouseEventKind::ScrollUp if is_list(state.screen) => press(state, KeyCode::Up, KeyModifiers::NONE),
        MouseEventKind::ScrollDown if is_list(state.screen) => press(state, KeyCode::Down, KeyModifiers::NONE),
        MouseEventKind::ScrollUp if transcript => {
            state.view.scroll = state.view.scroll.saturating_add(3);
        }
        MouseEventKind::ScrollDown if transcript => {
            state.view.scroll = state.view.scroll.saturating_sub(3);
        }
        MouseEventKind::Down(_) => {
            handle_click(state, mouse);
            // A click can leave the form at any time, and what was typed in it is a secret.
            if state.screen != Screen::Models {
                state.close_login();
                state.key_awaited = false;
            }
        }
        _ => {}
    }
}

fn handle_click(state: &mut AppState, mouse: MouseEvent) {
    let target = state.hit_at(mouse.column, mouse.row).map(str::to_owned);
    let in_menu = |target: &String| target.starts_with("mode:") || target == "bar:mode";
    if !target.as_ref().is_some_and(in_menu) {
        state.mode_menu = None;
    }
    let Some(target) = target else {
        return;
    };
    if let Some(name) = target.strip_prefix("slash:") {
        state.choose(name, find_slash(name).map(|spec| spec.id));
        return;
    }
    if let Some(rest) = target.strip_prefix("prompt:paste:") {
        if let Ok(code) = rest.parse::<u32>()
            && let Some(token) = char::from_u32(code)
        {
            state.open_paste(token);
        }
        return;
    }
    if let Some(spec) = COMMANDS.iter().find(|cmd| cmd.click_target == target) {
        state.run_command(spec.id);
        return;
    }
    handle_custom_mouse(state, &target);
}

/// Pages in which the wheel moves the picked row.
const fn is_list(screen: Screen) -> bool {
    matches!(
        screen,
        Screen::Help | Screen::Models | Screen::Sessions | Screen::Rewind | Screen::Settings
    )
}

fn handle_custom_mouse(state: &mut AppState, target: &str) {
    if let Some(id) = target.strip_prefix("home:session:") {
        state.open_session(id);
        return;
    }
    if let Some((item, code)) = target.strip_prefix("copy:").and_then(|rest| rest.split_once(':')) {
        let place = item.parse::<usize>().ok().zip(code.parse::<usize>().ok());
        let text = place.and_then(|(item, code)| match state.view.transcript.get(item)? {
            TranscriptItem::Reply { text, .. } => nth_code(text, code),
            _ => None,
        });
        if let Some(text) = text {
            state.copy(text);
        }
        return;
    }
    if let Some(rest) = target.strip_prefix("diff:") {
        handle_diff_click(state, rest);
        return;
    }
    if let Some(rest) = target.strip_prefix("files:open:") {
        open_file(state, rest);
        return;
    }
    if let Some(key) = target.strip_prefix("group:") {
        if !state.view.open_groups.remove(key) {
            state.view.open_groups.insert(key.to_owned());
        }
        return;
    }
    if let Some(index) = target.strip_prefix("tool:").and_then(|i| i.parse::<usize>().ok()) {
        if let Some(TranscriptItem::Tool { open, .. }) = state.view.transcript.get_mut(index) {
            *open = !*open;
        }
        return;
    }
    if let Some(action) = target.strip_prefix("turn:") {
        handle_turn(state, action);
        return;
    }
    if let Some(rest) = target.strip_prefix("think:") {
        if let Ok(index) = rest.parse::<usize>()
            && let Some(TranscriptItem::Thinking { open, .. }) = state.view.transcript.get_mut(index)
        {
            *open = !*open;
        }
        return;
    }
    if target.starts_with("tab:hidden:") {
        state.run_command(CommandId::Sessions);
        return;
    }
    if let Some(rest) = target.strip_prefix("queue:") {
        handle_queue(state, rest);
        return;
    }
    if let Some(index) = target.strip_prefix("at:").and_then(|index| index.parse().ok()) {
        files::accept(state, index);
        return;
    }
    if let Some(rest) = target.strip_prefix("models:") {
        handle_models(state, rest);
        return;
    }
    if let Some(rest) = target.strip_prefix("setup:") {
        handle_setup(state, rest);
        return;
    }
    if let Some(index) = target.strip_prefix("command:").and_then(|index| index.parse().ok()) {
        state.selected = index;
        press(state, KeyCode::Enter, KeyModifiers::NONE);
        return;
    }
    if let Some(index) = target.strip_prefix("setting:").and_then(|index| index.parse().ok()) {
        state.selected = index;
        toggle_setting(state);
        return;
    }
    if target == "tab:close" {
        state.close_session();
        return;
    }
    if let Some(rest) = target.strip_prefix("tab:") {
        if let Ok(index) = rest.parse::<usize>() {
            state.show_tab(index);
            state.open_screen(Screen::Session);
        }
        return;
    }
    if let Some(index) = target.strip_prefix("quit:").and_then(|i| i.parse::<usize>().ok()) {
        if let Some(choice) = state.leaving_choices().get(index) {
            state.leave(*choice);
        }
        return;
    }
    if target == "rewind:go" {
        activate_rewind(state);
        return;
    }
    if let Some(index) = target.strip_prefix("rewind:").and_then(|index| index.parse().ok()) {
        // The first click shows what would go back, the next one does it.
        if state.selected == index {
            activate_rewind(state);
        } else {
            state.selected = index;
        }
        return;
    }
    if let Some(letter) = target.strip_prefix("answer:") {
        if !answers::choose(state, letter) {
            answers::answer(state, letter);
        }
        return;
    }
    if let Some(id) = target.strip_prefix("plan:show:") {
        state.tell(SessionAction::ShowPlan(id.to_owned()));
        return;
    }
    if let Some(key) = target.strip_prefix("plan:") {
        if !answers::take_plan(state, key) {
            state.put_plan_away();
        }
        return;
    }
    if target == "bar:mode" {
        state.mode_menu = match state.mode_menu {
            Some(_) => None,
            None => Some(modes::index_of(state.view.mode)),
        };
        return;
    }
    if let Some(entry) = target
        .strip_prefix("mode:")
        .and_then(|index| MODES.get(index.parse::<usize>().ok()?))
    {
        state.set_mode(entry.mode);
        return;
    }
    if matches!(target, "bar:model" | "bar:provider") {
        state.run_command(CommandId::Models);
        return;
    }
    if target == "bar:effort" {
        state.run_command(CommandId::Effort);
        return;
    }
    if target == "header:needs" {
        let waiting = state.sessions_open().position(SessionView::needs_you);
        if let Some(index) = waiting {
            state.show_tab(index);
        }
        state.open_screen(Screen::Session);
        return;
    }
    match target {
        // The error in the header leads here from every screen.
        "key:latest" => {
            state.open_screen(Screen::Session);
            state.view.scroll = 0;
        }
        "key:back" => handle_escape(state),
        "key:stop" if state.view.member_state != MemberState::Idle => state.tell(SessionAction::Cancel),
        "key:send" => handle_enter(state, Send::by_choice(state.while_working)[0]),
        "key:setup" => state.open_setup(),
        "key:next" => state.advance_setup(),
        "key:turn" => state.turn_setup(true),
        "key:keys" => state.run_command(CommandId::Help),
        "key:docs" => open_docs(state),
        "key:rerun" => state.push_action(UiAction::RerunDoctor),
        "ctx:compact" => state.run_command(CommandId::Compact),
        "key:resume" | "key:run" => press(state, KeyCode::Enter, KeyModifiers::NONE),
        "key:change" => press(state, KeyCode::Tab, KeyModifiers::NONE),
        "key:fork" => press(state, KeyCode::Char('f'), KeyModifiers::ALT),
        "key:delete" => press(state, KeyCode::Char('x'), KeyModifiers::ALT),
        "key:quit" => state.run_command(CommandId::Quit),
        _ => {}
    }
}

/// A click on a button that stands for a key.
fn press(state: &mut AppState, code: KeyCode, held: KeyModifiers) {
    handle_key(state, KeyEvent::new(code, held));
}

/// A click on the queue: what Enter does, or something for one message, as `steer:0`.
fn handle_queue(state: &mut AppState, target: &str) {
    match target {
        "choose:queue" => return state.choose_while_working(WhileWorking::Queue),
        "choose:steer" => return state.choose_while_working(WhileWorking::Steer),
        "send" => return handle_enter(state, Send::Queue),
        "send:steer" => return handle_enter(state, Send::Steer),
        "send:now" => return handle_enter(state, Send::SteerNow),
        _ => {}
    }
    let Some((action, index)) = target.split_once(':') else {
        return;
    };
    let Ok(index) = index.parse::<usize>() else {
        return;
    };
    match action {
        "steer" => state.push_queued(index, Send::Steer),
        "now" => state.push_queued(index, Send::SteerNow),
        "edit" => drop(state.edit_queued(index)),
        "drop" => drop(state.unqueue(index)),
        _ => {}
    }
}

/// Opens the diff viewer at one file. The list that comes back from the host keeps it open.
fn open_file(state: &mut AppState, path: &str) {
    let known = state
        .view
        .changes
        .files
        .iter()
        .position(|entry| entry.file.path == path);
    let index = known.or_else(|| {
        // Not looked at before: start from the list the panel has.
        let entries = state.view.files.iter().map(|file| FileDiff {
            file: file.clone(),
            diff: String::new(),
            changed_outside: false,
        });
        let entries: Vec<FileDiff> = entries.collect();
        state.view.changes.update(entries);
        state
            .view
            .changes
            .files
            .iter()
            .position(|entry| entry.file.path == path)
    });
    state.view.changes.show(index.unwrap_or(0));
    state.run_command(CommandId::Diff);
}

/// `copy`, `retry` and `fork` on the line that closes the last turn.
fn handle_turn(state: &mut AppState, action: &str) {
    let start = state.view.transcript.iter().rposition(|item| {
        matches!(
            item,
            TranscriptItem::User { steer: false, .. } | TranscriptItem::Building { .. }
        )
    });
    let turn = &state.view.transcript[start.unwrap_or(0)..];
    match action {
        "copy" => {
            let replies = turn.iter().filter_map(|item| match item {
                TranscriptItem::Reply { text, .. } => Some(text.trim()),
                _ => None,
            });
            let text = replies.collect::<Vec<_>>().join("\n\n");
            state.copy(text);
        }
        "retry" => {
            if let Some(TranscriptItem::User { text, .. } | TranscriptItem::Building { text, .. }) = turn.first() {
                let text = text.clone();
                state.send(text, Send::Queue);
            }
        }
        "fork" => {
            let id = state.view.id.clone();
            state.push_action(UiAction::ForkSession(id));
        }
        _ => {}
    }
}

/// A click in the model list: a row, a key at its foot, or a line of the form.
fn handle_models(state: &mut AppState, target: &str) {
    let row = target.strip_prefix("row:").and_then(|index| index.parse().ok());
    match row {
        // The first click picks the row, the next one uses it.
        Some(index) if state.selected != index => {
            state.close_login();
            state.selected = index;
            state.pick_moved = true;
        }
        Some(_) if state.connect.is_some() => {}
        Some(_) => activate_model_selection(state),
        None if target == "part" => state.pick_next_part(),
        None => press(state, KeyCode::Enter, KeyModifiers::NONE),
    }
}

/// A click on an answer of setup takes it.
fn handle_setup(state: &mut AppState, target: &str) {
    let (question, index) = target.split_once(':').unwrap_or((target, ""));
    let index: usize = index.parse().unwrap_or(0);
    match question {
        "look" => {
            state.setup_row = SetupRow::Look;
            state.take_look(LOOKS[index.min(LOOKS.len() - 1)]);
        }
        "mode" => {
            state.setup_row = SetupRow::Permissions;
            if let Some(spec) = state.setup_modes().get(index) {
                state.take_mode(spec.mode);
            }
        }
        "model" => {
            state.setup_row = SetupRow::Model;
            state.open_models();
        }
        "start" => state.close_setup(),
        _ => {}
    }
}
