//! The settings with a few fixed values, one row each. The Settings screen draws this list and its keys
//! change it, so a new setting is one entry here.

use ez_protocol::{Look, Motion, Setting, TranscriptMode, WhileWorking};

use crate::modes;
use crate::store::AppState;
use crate::theme::look_label;

/// One setting.
pub struct Preference {
    /// Its name in the list.
    pub name: &'static str,
    /// What it changes.
    pub note: &'static str,
    /// Its value now, in words.
    pub value: fn(&AppState) -> &'static str,
    /// Moves it to its next value and returns what to save.
    pub change: fn(&mut AppState) -> Setting,
}

/// Every setting, in the order shown.
pub const PREFERENCES: &[Preference] = &[
    Preference {
        name: "look",
        note: "dark, light, mono or your terminal's own colours",
        value: |state| look_label(state.look),
        change: |state| {
            state.look = match state.look {
                Look::Void => Look::Paper,
                Look::Paper => Look::Mono,
                Look::Mono => Look::Term16,
                Look::Term16 => Look::Void,
            };
            Setting::Look(state.look)
        },
    },
    Preference {
        name: "motion",
        note: "calm stills the scene on Home, off stills all",
        value: |state| match state.motion {
            Motion::Full => "Full",
            Motion::Calm => "Calm",
            Motion::Off => "Off",
        },
        change: |state| {
            state.motion = match state.motion {
                Motion::Full => Motion::Calm,
                Motion::Calm => Motion::Off,
                Motion::Off => Motion::Full,
            };
            Setting::Motion(state.motion)
        },
    },
    Preference {
        name: "mouse",
        note: "clicks and the wheel; off lets you select text",
        value: |state| on_off(state.mouse_enabled),
        change: |state| {
            state.mouse_enabled = !state.mouse_enabled;
            Setting::Mouse(state.mouse_enabled)
        },
    },
    Preference {
        name: "timestamps",
        note: "the time of day on messages",
        value: |state| on_off(state.timestamps),
        change: |state| {
            state.timestamps = !state.timestamps;
            Setting::Timestamps(state.timestamps)
        },
    },
    Preference {
        name: "permissions",
        note: "what new sessions may do without asking",
        value: |state| modes::spec(state.default_mode).name,
        change: |state| {
            state.default_mode = modes::next(state.default_mode);
            state.set_mode(state.default_mode);
            Setting::Mode(state.default_mode)
        },
    },
    Preference {
        name: "sandbox",
        note: "commands write only inside the project",
        value: |state| on_off(state.sandbox),
        change: |state| {
            state.sandbox = !state.sandbox;
            Setting::Sandbox(state.sandbox)
        },
    },
    Preference {
        name: "thinking effort",
        note: "how hard the model thinks before it answers",
        value: |state| state.effort.name(),
        change: |state| {
            state.change_effort();
            Setting::Effort(state.effort)
        },
    },
    Preference {
        name: "transcript",
        note: "collapsed tool groups, per-step, or full verbose",
        value: |state| match state.transcript {
            TranscriptMode::Compact => "compact (tools collapsed)",
            TranscriptMode::Detailed => "detailed (per-step)",
            TranscriptMode::Verbose => "verbose (all expanded)",
        },
        change: |state| {
            state.transcript = match state.transcript {
                TranscriptMode::Compact => TranscriptMode::Detailed,
                TranscriptMode::Detailed => TranscriptMode::Verbose,
                TranscriptMode::Verbose => TranscriptMode::Compact,
            };
            Setting::Transcript(state.transcript)
        },
    },
    Preference {
        name: "while it works",
        note: "what Enter does while a turn runs",
        value: |state| match state.while_working {
            WhileWorking::Queue => "Enter queues your message",
            WhileWorking::Steer => "Enter steers the running turn",
        },
        change: |state| {
            state.while_working = match state.while_working {
                WhileWorking::Queue => WhileWorking::Steer,
                WhileWorking::Steer => WhileWorking::Queue,
            };
            Setting::WhileWorking(state.while_working)
        },
    },
];

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}
