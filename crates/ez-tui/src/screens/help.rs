//! Help: every command with its key, and the keys that are not commands, in one list to search and run from.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::commands::{CommandGroup, CommandId, CommandSpec, filter_commands};
use crate::kit::{Segs, pad};
use crate::screens::sheet::{Item, Sheet, draw_items};
use crate::store::AppState;
use crate::theme::{Hue, Palette};

/// Keys that do something without being a command, by what they are for.
const KEYS: &[(&str, &[(&str, &str)])] = &[
    (
        "typing",
        &[
            ("⏎", "send"),
            ("⇧⏎  ^j", "new line"),
            ("↑ ↓", "move between lines, then earlier prompts"),
            ("← →", "move cursor"),
            ("tab", "complete a command or a file name"),
            ("home end  ^a ^e", "start or end of the prompt"),
            ("backspace delete", "delete before or after the cursor"),
            ("^w", "delete the word before"),
            ("^u", "clear the line"),
            ("^v", "attach image from clipboard"),
            ("^c", "clear, stop, or twice to leave"),
        ],
    ),
    (
        "while it works",
        &[
            ("esc", "stop"),
            ("alt+⏎", "steer the turn, or queue"),
            ("^g", "steer it now"),
            ("pgup pgdn", "scroll transcript"),
        ],
    ),
    (
        "in the queue",
        &[
            ("alt+q  esc", "queue actions: focus or leave the queue"),
            ("↑ ↓  home end", "pick a queued message"),
            ("s", "steer before the next step"),
            ("n", "steer now, stopping the step first"),
            ("e", "move queued message into the prompt to edit"),
            ("x  delete", "drop queued message"),
        ],
    ),
    (
        "answering",
        &[
            ("y", "allow once, or build plan in Build mode"),
            ("a", "allow this turn, or build plan in Auto mode"),
            ("n", "refuse"),
            ("d", "show full details"),
            ("e", "edit open plan in the prompt"),
            ("r", "retry after a retryable error"),
            ("m", "switch model after a retryable error"),
        ],
    ),
    (
        "starting a prompt with",
        &[("/", "a command"), ("@", "a file"), ("!", "a shell command of yours")],
    ),
    (
        "in find",
        &[
            ("⏎  ↓", "next match"),
            ("⇧⏎  ↑", "previous match"),
            ("esc", "close find"),
        ],
    ),
    (
        "reviewing changes",
        &[
            ("a", "approve or take back approval for file"),
            ("b", "write to the model about file"),
            ("tab", "next file"),
            ("s", "split one or two columns"),
            ("j  k", "next or previous change"),
            ("space  pgup pgdn", "scroll changes by a page"),
            ("home  end", "start or end of changes"),
        ],
    ),
    (
        "in a list",
        &[
            ("pgup pgdn", "move by ten lines"),
            ("home end", "start or end of list"),
            ("tab", "next part of the model list"),
            ("^r", "refresh live model catalog in models"),
            ("^l", "sign in with ChatGPT OAuth in models"),
            ("r", "check setup again in settings"),
            ("← →", "change answer in setup"),
            ("alt+f", "fork the picked session"),
            ("alt+x", "delete the picked session"),
        ],
    ),
];

/// The colour of a group's name.
const fn group_hue(group: CommandGroup) -> Hue {
    match group {
        CommandGroup::Recent => Hue::Acc,
        CommandGroup::Session => Hue::Ok,
        CommandGroup::Models => Hue::Cyan,
        CommandGroup::View => Hue::Warn,
        CommandGroup::Ez => Hue::Vio,
    }
}

/// Draws the list over what is behind it.
pub fn draw_help(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let items = items(state, pal);
    let sheet = Sheet {
        title: "help",
        hue: Hue::Vio,
        width: 84,
        ask: Some("type to search commands and keys"),
        note: "",
        keys: &[("⏎", "run", "key:run"), ("↑↓", "move", "")],
    };
    let list = sheet.open(buf, area, items.len(), state, pal);
    draw_items(buf, list, &items, state, pal);
}

fn items(state: &AppState, pal: Palette) -> Vec<Item> {
    let commands = filter_commands(&state.query);
    let mut items = Vec::new();
    let mut last = None;
    for (index, command) in commands.iter().enumerate() {
        if last != Some(command.group) {
            head(&mut items, command.group.title(), group_hue(command.group), pal);
            last = Some(command.group);
        }
        items.push(row(command, index, pal));
    }
    let needle = state.query.trim().to_lowercase();
    for (title, keys) in KEYS {
        let fits = |(key, word): &&(&str, &str)| word.contains(&needle) || key.contains(&needle);
        let found: Vec<_> = keys.iter().filter(fits).collect();
        if found.is_empty() {
            continue;
        }
        head(&mut items, title, Hue::Line, pal);
        items.extend(found.into_iter().map(|(key, word)| {
            let words = vec![(pad("", 12), pal.text()), ((*word).to_owned(), pal.text())];
            Item::Row(words, vec![((*key).to_owned(), pal.dim())], "key:back".to_owned())
        }));
    }
    if items.is_empty() {
        items.push(Item::Text(vec![("Nothing fits.".to_owned(), pal.dim())], Segs::new()));
    }
    items
}

fn head(items: &mut Vec<Item>, title: &str, hue: Hue, pal: Palette) {
    if !items.is_empty() {
        items.push(Item::Gap);
    }
    let lit = pal.is_lit() && hue != Hue::Line;
    let style = if lit { pal.fg(pal.hue_color(hue)) } else { pal.dim() };
    items.push(Item::Head(vec![(title.to_owned(), style)], Segs::new()));
}

fn row(command: &CommandSpec, index: usize, pal: Palette) -> Item {
    let left = vec![
        (pad(command.slash, 12), pal.cyan()),
        (pad(command.label, 22), pal.ink()),
        (command.description.to_owned(), pal.dim()),
    ];
    // Shift+tab goes to the next mode, not to a certain one.
    let key = if matches!(command.id, CommandId::SetMode(_)) {
        ""
    } else {
        command.key
    };
    Item::Row(left, vec![(key.to_owned(), pal.dim())], format!("command:{index}"))
}
