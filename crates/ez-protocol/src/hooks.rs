//! Commands of the user's own that run at fixed moments of a session, in the shape other coding tools use.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The hooks of one config file, by the moment they run at.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields, rename_all = "PascalCase")]
pub struct Hooks {
    /// Before the first message of a session, new or opened again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub session_start: Vec<HookGroup>,
    /// Before a tool runs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pre_tool_use: Vec<HookGroup>,
    /// After a tool has run.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub post_tool_use: Vec<HookGroup>,
    /// When the model is about to end its turn.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stop: Vec<HookGroup>,
}

impl Hooks {
    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// Hooks that run for the same tools.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HookGroup {
    /// The tools it is for: names with `|` between them, or a regular expression. Empty or `*` is every tool. At a
    /// session's start it is `startup` or `resume`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub matcher: String,
    /// What runs.
    pub hooks: Vec<Hook>,
}

/// One command to run.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hook {
    /// The kind of hook. Only commands can be run.
    #[serde(rename = "type", default)]
    pub kind: HookKind,
    /// The command line, for the shell. With `args`, the program.
    pub command: String,
    /// The arguments of a program that is started without a shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    /// Seconds it may take. 600 when it is left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
}

/// What a hook is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HookKind {
    /// A command.
    #[default]
    Command,
}

#[cfg(test)]
mod tests {
    use super::{Hook, Hooks};

    #[test]
    fn hooks_are_read_in_the_shape_other_tools_use() -> Result<(), serde_json::Error> {
        let text = r#"{ "PreToolUse": [{ "matcher": "Bash", "hooks": [
            { "type": "command", "command": "./check.sh", "timeout": 5 }] }] }"#;
        let hooks: Hooks = serde_json::from_str(text)?;
        let check = Hook {
            command: "./check.sh".to_owned(),
            timeout: Some(5),
            ..Hook::default()
        };
        assert_eq!(hooks.pre_tool_use[0].matcher, "Bash");
        assert_eq!(hooks.pre_tool_use[0].hooks, [check]);
        assert!(!hooks.is_empty());
        assert_eq!(serde_json::to_string(&Hooks::default())?, "{}");
        for unknown in [
            r#"{ "PreCompact": [] }"#,
            r#"{ "Stop": [{ "hooks": [{ "type": "http", "command": "x" }] }] }"#,
            r#"{ "Stop": [{ "hooks": [{ "command": "x", "async": true }] }] }"#,
        ] {
            assert!(serde_json::from_str::<Hooks>(unknown).is_err(), "{unknown}");
        }
        Ok(())
    }
}
