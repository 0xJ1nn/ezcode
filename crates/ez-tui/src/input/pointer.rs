//! Clicks and the wheel.

use crossterm::event::{MouseEvent, MouseEventKind};
use ez_core::Setting;
use ez_protocol::MemberState;

use crate::commands::{COMMANDS, CommandId, find_slash};
use crate::input::actions::{activate_rewind, advance_onboarding};
use crate::input::{answers, handle_enter};
use crate::store::{AppState, Screen, TranscriptItem, UiAction};

/// Handles one crossterm mouse event using registered click targets and wheel scroll.
pub fn handle_mouse(state: &mut AppState, mouse: MouseEvent) {
    if !state.mouse_enabled {
        return;
    }
    match mouse.kind {
        MouseEventKind::ScrollUp => state.scroll = state.scroll.saturating_add(3),
        MouseEventKind::ScrollDown => state.scroll = state.scroll.saturating_sub(3),
        MouseEventKind::Down(_) => {
            let Some(target) = state.hit_at(mouse.column, mouse.row).map(str::to_owned) else {
                return;
            };
            if let Some(rest) = target.strip_prefix("slash:") {
                if let Some(spec) = find_slash(rest) {
                    let id = spec.id;
                    state.clear_input();
                    state.run_command(id);
                }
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
            if let Some(rest) = target.strip_prefix("help:tab:") {
                if let Ok(tab) = rest.parse::<usize>() {
                    state.tab = tab % 2;
                    state.query.clear();
                }
                return;
            }
            if let Some(spec) = COMMANDS.iter().find(|cmd| cmd.click_target == target) {
                state.run_command(spec.id);
                return;
            }
            handle_custom_mouse(state, &target);
        }
        _ => {}
    }
}

fn handle_custom_mouse(state: &mut AppState, target: &str) {
    if let Some(rest) = target.strip_prefix("style:") {
        if let Some((element, style)) = rest.split_once(':')
            && let (Ok(element), Ok(style)) = (element.parse::<usize>(), style.parse::<usize>())
            && let Some(element) = crate::styles::ELEMENTS.get(element)
            && element.choose(&mut state.styles, style)
        {
            state.push_action(UiAction::Save(vec![Setting::Styles(state.styles.clone())]));
        }
        return;
    }
    if let Some(id) = target.strip_prefix("home:session:") {
        state.push_action(UiAction::ResumeSession(id.to_owned()));
        state.screen = Screen::Session;
        return;
    }
    if let Some(rest) = target.strip_prefix("think:") {
        if let Ok(index) = rest.parse::<usize>()
            && let Some(TranscriptItem::Thinking { open, .. }) = state.transcript.get_mut(index)
        {
            *open = !*open;
        }
        return;
    }
    if target.starts_with("tab:hidden:") {
        state.run_command(CommandId::Sessions);
        return;
    }
    if let Some(rest) = target.strip_prefix("tab:") {
        if let Ok(index) = rest.parse::<usize>()
            && index != state.current_tab
            && let Some(open) = state.open_sessions.get(index)
            && !open.id.is_empty()
        {
            let id = open.id.clone();
            state.push_action(UiAction::ResumeSession(id));
            state.screen = Screen::Session;
        }
        return;
    }
    if target == "rewind:go" {
        activate_rewind(state);
        return;
    }
    if let Some(index) = target.strip_prefix("rewind:").and_then(|index| index.parse().ok()) {
        state.selected = index;
        return;
    }
    if let Some(letter) = target.strip_prefix("answer:") {
        if !answers::choose(state, letter) {
            answers::answer(state, letter);
        }
        return;
    }
    if target == "bar:mode" {
        state.permission_mode = match state.permission_mode {
            ez_core::PermissionMode::Ask => ez_core::PermissionMode::Build,
            ez_core::PermissionMode::Build => ez_core::PermissionMode::Ask,
        };
        let mode = state.permission_mode;
        state.push_action(UiAction::SetMode(mode));
        return;
    }
    if target == "bar:model" {
        state.run_command(CommandId::Models);
        return;
    }
    if target == "header:needs" {
        state.screen = Screen::Session;
        return;
    }
    match target {
        "key:back" => state.screen = Screen::Session,
        "key:stop" if state.member_state != MemberState::Idle => state.push_action(UiAction::Cancel),
        "key:send" | "key:start" => handle_enter(state),
        "key:setup" => state.screen = Screen::Onboarding,
        "key:next" => advance_onboarding(state),
        "key:rerun" => state.push_action(UiAction::RerunDoctor),
        "ctx:compact" => state.run_command(CommandId::Compact),
        "key:quit" => state.run_command(CommandId::Quit),
        _ => {}
    }
}
