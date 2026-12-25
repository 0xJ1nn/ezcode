//! Command-line argument parsing for the `ez` binary (no extra parser dependency).

use ez_core::{LayoutMode, Look, Motion, PermissionMode};
use ez_models::Effort;

use crate::output::HELP_GENERAL;

/// Top-level command chosen by the user on the command line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CliAction {
    /// Launch the full-screen terminal UI (default when no subcommand or prompt flag is passed).
    #[default]
    Tui,
    /// Print `ez <version>` and exit 0.
    Version,
    /// Print this help text and exit 0.
    Help(&'static str),
    /// Run a single prompt headlessly and print the reply text.
    Print(String),
    /// Run a single prompt headlessly and stream JSONL `ez-protocol` events.
    Json(String),
    /// Run terminal and environment diagnostics.
    Doctor,
    /// Install the newest release.
    Update,
    /// Launch the guided setup UI.
    Setup,
    /// Bring the slash commands of other coding tools over.
    Import {
        /// Only list them.
        dry_run: bool,
    },
    /// Print the generated JSON Schema for `config.jsonc`.
    Schema,
    /// See to the background server.
    Server(ServerAction),
}

/// What to do about the background server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerAction {
    /// Print what it is doing.
    Status,
    /// End it.
    Stop,
    /// Be the server. `ez` starts itself this way; `ez server --help` lists it too.
    Run,
}

/// Parsed CLI options and chosen action.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliArgs {
    /// Selected action.
    pub action: CliAction,
    /// Optional `provider/model` override.
    pub model: Option<String>,
    /// Optional permission mode override.
    pub mode: Option<PermissionMode>,
    /// Optional override of how hard the model thinks.
    pub effort: Option<Effort>,
    /// Optional layout override.
    pub layout: Option<LayoutMode>,
    /// Optional look override.
    pub look: Option<Look>,
    /// Optional motion override.
    pub motion: Option<Motion>,
    /// Disable terminal mouse capture.
    pub no_mouse: bool,
    /// Allow trusted actions once during headless `-p` / `--json` runs, and import without a question.
    pub yes: bool,
    /// Optional session id to resume.
    pub resume: Option<String>,
    /// Do not save the headless session log.
    pub no_session: bool,
}

mod parse;

pub use parse::parse_args;

/// Prints concise usage help.
pub fn help_text() -> &'static str {
    HELP_GENERAL
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &[&str]) -> Result<CliArgs, String> {
        parse_args(&raw.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn parses_flags_and_subcommands_in_any_order() {
        let action = |raw: &[&str]| parse(raw).map(|args| args.action);
        assert_eq!(action(&["-p", "hello"]), Ok(CliAction::Print("hello".to_owned())));
        assert_eq!(action(&["hello", "-p"]), Ok(CliAction::Print("hello".to_owned())));
        assert_eq!(
            action(&["--print", "hi", "there"]),
            Ok(CliAction::Print("hi there".to_owned()))
        );
        assert_eq!(
            action(&["--json", "--mode=build", "hi"]),
            Ok(CliAction::Json("hi".to_owned()))
        );
        assert_eq!(action(&["--json", "-foo"]), Ok(CliAction::Json("-foo".to_owned())));
        for word in ["doctor", "update", "setup", "import", "server", "schema", "stop", "run"] {
            assert_eq!(
                action(&["-p", word]),
                Ok(CliAction::Print(word.to_owned())),
                "a prompt word that names a subcommand"
            );
        }
        assert_eq!(
            action(&["--json", "explain", "the", "schema", "and", "run", "doctor"]),
            Ok(CliAction::Json("explain the schema and run doctor".to_owned()))
        );
        assert_eq!(
            action(&["-y", "import", "--dry-run"]),
            Ok(CliAction::Import { dry_run: true })
        );
        assert_eq!(action(&["--mode", "ask", "doctor"]), Ok(CliAction::Doctor));
        assert_eq!(
            action(&["doctor", "--help"]),
            Ok(CliAction::Help(crate::output::HELP_DOCTOR))
        );
        assert_eq!(action(&["-p", "--help"]), Ok(CliAction::Help(HELP_GENERAL)));
        assert_eq!(action(&["--json", "--version"]), Ok(CliAction::Version));
        assert_eq!(action(&["server", "stop"]), Ok(CliAction::Server(ServerAction::Stop)));
        let raw = [
            "--json",
            "--model=x/y",
            "--layout=wide",
            "-r",
            "id",
            "--no-session",
            "--",
            "--x",
        ];
        let parsed = parse(&raw);
        assert!(parsed.is_ok_and(|args| args.action == CliAction::Json("--x".to_owned())
            && args.model.as_deref() == Some("x/y")
            && args.layout.as_ref().is_some_and(|l| *l == ez_core::LayoutMode::Wide)
            && args.resume.as_deref() == Some("id")
            && args.no_session));
    }

    #[test]
    fn rejects_bad_arguments() {
        let cases: &[(&[&str], &str)] = &[
            (&["--not-a-flag"], "unknown argument"),
            (&["-p", "--json", "hi"], "either -p or --json"),
            (&["-p", "-p", "hi"], "only be given once"),
            (&["hi"], "unknown argument"),
            (&["doctor", "-p", "hi"], "cannot combine"),
            (&["doctor", "update"], "two subcommands"),
            (&["--no-session", "doctor"], "only valid with -p"),
            (&["--dry-run", "doctor"], "only valid with import"),
            (&["server", "stop", "run"], "takes one of"),
            (&["run"], "only valid after `server`"),
            (&["-r"], "needs a session id"),
            (&["--model"], "needs provider/model"),
            (&["--model="], "needs provider/model"),
            (&["--model", ""], "needs provider/model"),
            (&["--model", "a/b", "--model", "c/d"], "may only be given once"),
            (&["-r", "a", "--resume=b"], "may only be given once"),
            (&["-p", ""], "needs a prompt string"),
            (&["-p", "  "], "needs a prompt string"),
            (&["--yes=1"], "does not take a value"),
        ];
        for (raw, needle) in cases {
            let said = parse(raw).err().unwrap_or_default();
            assert!(said.contains(needle), "{raw:?}: {said}");
        }
    }
}
