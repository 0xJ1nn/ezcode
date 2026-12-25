//! The slash command list drawn above the prompt.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::commands::{CommandId, find_slash, slash_matches};
use crate::prompt::popup::{self, Popup};
use crate::prompt::wrap::cells;
use crate::store::AppState;
use crate::theme::{Hue, Palette};

/// Returns the slash query when the whole prompt is `/` followed by word characters.
pub fn query(input: &str) -> Option<&str> {
    let rest = input.strip_prefix('/')?;
    if rest.chars().all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-') {
        Some(rest)
    } else {
        None
    }
}

/// Why `line` cannot be sent, when it starts with a name that is no command or skill, or with a command that
/// takes no text. A space in front sends any line.
pub(crate) fn refusal(state: &AppState, line: &str) -> Option<String> {
    let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if query(name)?.is_empty() {
        return None;
    }
    if find_slash(name).is_some() {
        return (!rest.is_empty()).then(|| format!("{name} takes no text after it"));
    }
    let known = state.view.skills.as_ref().unwrap_or(&state.skills);
    let skill = known.iter().any(|(skill, _)| skill == name);
    (!skill).then(|| format!("there is no command {name}"))
}

/// One row of the list: a command of `ez`, or a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry<'a> {
    /// What to type, with the slash.
    pub name: &'a str,
    /// What it is for.
    pub note: &'a str,
    /// The command it runs. A skill has none: its name is sent as a message.
    pub command: Option<CommandId>,
}

/// Returns what matches when the slash list should be open for `state`: commands first, then skills.
pub fn candidates(state: &AppState) -> Vec<Entry<'_>> {
    if state.view.slash_closed {
        return Vec::new();
    }
    let Some(q) = query(&state.view.input) else {
        return Vec::new();
    };
    let commands = slash_matches(q).into_iter().map(|command| Entry {
        name: command.slash,
        note: command.description,
        command: Some(command.id),
    });
    let wanted = q.to_ascii_lowercase();
    let known = state.view.skills.as_ref().unwrap_or(&state.skills);
    let skills = known
        .iter()
        .filter(|(name, _)| find_slash(name).is_none())
        .filter(|(name, _)| name.to_ascii_lowercase().contains(&wanted))
        .map(|(name, note)| Entry {
            name,
            note,
            command: None,
        });
    let mut found: Vec<Entry<'_>> = commands.chain(skills).collect();
    // What starts with the letters typed comes before what only holds them.
    let starts = |entry: &Entry<'_>| entry.name[1..].to_ascii_lowercase().starts_with(&wanted);
    found.sort_by_key(|entry| !starts(entry));
    found
}

/// Draws what matches, over the prompt.
pub(super) fn draw(buf: &mut Buffer, prompt: Rect, state: &mut AppState, pal: Palette) {
    let found = candidates(state);
    if found.is_empty() {
        return;
    }
    let longest = found.iter().map(|entry| cells(entry.name)).max().unwrap_or(0);
    let popup = Popup {
        title: "commands",
        hue: Hue::Vio,
        rows: found.iter().map(|entry| (entry.name, entry.note)).collect(),
        picked: state.view.slash_pick,
        names: (longest + 1).clamp(12, 24),
    };
    let places = popup::draw(buf, prompt, &popup, pal);
    let hits = places
        .into_iter()
        .map(|(place, index)| (place, format!("slash:{}", found[index].name)));
    let hits: Vec<_> = hits.collect();
    for (place, target) in hits {
        state.add_hit(place, target);
    }
}

/// Returns what is selected in the slash list.
pub fn selected(state: &AppState) -> Option<Entry<'_>> {
    let all = candidates(state);
    let last = all.len().checked_sub(1)?;
    all.get(state.view.slash_pick.min(last)).copied()
}
