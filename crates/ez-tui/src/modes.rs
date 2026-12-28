//! What each permission mode is called, what it means and its colour. Every place that shows or changes
//! the mode reads this list; the first entry follows the last when cycling.

use ez_protocol::PermissionMode;

use crate::theme::Hue;

/// A permission mode as the screen shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeSpec {
    /// The mode.
    pub mode: PermissionMode,
    /// Its name.
    pub name: &'static str,
    /// What it does, in a few words.
    pub note: &'static str,
    /// Its colour.
    pub hue: Hue,
}

/// Every mode, from the one that changes nothing to the one that never asks.
pub const MODES: [ModeSpec; 5] = [
    ModeSpec {
        mode: PermissionMode::Plan,
        name: "Plan",
        note: "reads and asks, changes nothing",
        hue: Hue::Vio,
    },
    ModeSpec {
        mode: PermissionMode::Ask,
        name: "Ask",
        note: "asks before every change and command",
        hue: Hue::Cyan,
    },
    ModeSpec {
        mode: PermissionMode::Build,
        name: "Build",
        note: "edits freely, asks to leave the sandbox",
        hue: Hue::Acc,
    },
    ModeSpec {
        mode: PermissionMode::Auto,
        name: "Auto",
        note: "no questions, sandboxed and checked",
        hue: Hue::Warn,
    },
    ModeSpec {
        mode: PermissionMode::Bypass,
        name: "Bypass",
        note: "no questions, no sandbox, no checks",
        hue: Hue::Err,
    },
];

/// Where a mode sits in [`MODES`].
pub fn index_of(mode: PermissionMode) -> usize {
    match mode {
        PermissionMode::Plan => 0,
        PermissionMode::Ask => 1,
        PermissionMode::Build => 2,
        PermissionMode::Auto => 3,
        PermissionMode::Bypass => 4,
    }
}

/// How a mode is shown.
pub fn spec(mode: PermissionMode) -> ModeSpec {
    MODES[index_of(mode)]
}

/// The mode after this one.
pub fn next(mode: PermissionMode) -> PermissionMode {
    MODES[(index_of(mode) + 1) % MODES.len()].mode
}

#[cfg(test)]
mod tests {
    use super::{MODES, next, spec};

    #[test]
    fn every_mode_is_where_its_index_says_and_cycling_visits_them_all() {
        let mut mode = MODES[0].mode;
        for entry in MODES {
            assert_eq!(spec(entry.mode), entry);
            assert_eq!(mode, entry.mode);
            mode = next(mode);
        }
        assert_eq!(mode, MODES[0].mode);
    }
}
