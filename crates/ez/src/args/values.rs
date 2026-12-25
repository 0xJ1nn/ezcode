//! The words an option accepts.

use ez_core::{LayoutMode, Look, Motion, PermissionMode};

macro_rules! parser {
    ($name:ident, $ty:ty, $label:literal, $names:literal, $($word:literal => $value:expr),+ $(,)?) => {
        pub(super) fn $name(value: &str) -> Result<$ty, String> {
            match value {
                $($word => Ok($value),)+
                other => Err(format!(concat!("unknown ", $label, " `{}`; use ", $names), other)),
            }
        }
    };
}
parser!(parse_mode, PermissionMode, "mode", "ask, build, auto or bypass",
    "ask" => PermissionMode::Ask, "build" => PermissionMode::Build,
    "auto" => PermissionMode::Auto, "bypass" => PermissionMode::Bypass);
parser!(parse_layout, LayoutMode, "layout", "auto, compact, or wide",
    "auto" => LayoutMode::Auto, "compact" => LayoutMode::Compact, "wide" => LayoutMode::Wide);
parser!(parse_look, Look, "look", "void, paper, mono, or term16",
    "void" => Look::Void, "paper" => Look::Paper, "mono" => Look::Mono, "term16" => Look::Term16);
parser!(parse_motion, Motion, "motion", "full, calm, or off",
    "full" => Motion::Full, "calm" => Motion::Calm, "off" => Motion::Off);
