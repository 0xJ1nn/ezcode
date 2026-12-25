//! Command-line argument parsing for the `ez` binary (no extra parser dependency).

use ez_core::{Config, LayoutMode, Look, Motion, PermissionMode};
use ez_models::Effort;
use ez_protocol::ModelId;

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
    /// Optional model override: `provider/id`, or an id of the configured provider.
    pub model: Option<String>,
    /// Optional address override for this run's model provider.
    pub base_url: Option<String>,
    /// Optional environment variable name for this run's model provider key.
    pub key_env: Option<String>,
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
mod values;

pub use parse::parse_args;

/// Prints concise usage help.
pub fn help_text() -> &'static str {
    HELP_GENERAL
}

/// Applies this run's flags to the loaded configuration.
pub(crate) fn apply_overrides(cfg: &mut Config, args: &CliArgs, resumed: Option<&ModelId>) {
    if let Some(model_str) = &args.model {
        if let Some((provider, id)) = model_str.split_once('/') {
            if cfg.provider != provider {
                cfg.base_url = None;
                cfg.context_window = None;
            }
            cfg.provider = provider.to_owned();
            cfg.model = id.to_owned();
        } else {
            cfg.model = model_str.clone();
        }
    }
    let provider = if args.model.is_some() {
        cfg.provider.clone()
    } else {
        resumed.map_or_else(|| cfg.provider.clone(), |model| model.provider.clone())
    };
    let named = !provider.is_empty();
    if let Some(address) = args.base_url.as_ref().filter(|_| named) {
        cfg.providers.entry(provider.clone()).or_default().base_url = Some(address.clone());
    }
    if let Some(name) = args.key_env.as_ref().filter(|_| named) {
        cfg.providers.entry(provider).or_default().key_env = Some(name.clone());
    }
    if let Some(mode) = args.mode {
        cfg.permissions.mode = mode;
    }
    if let Some(effort) = args.effort {
        cfg.effort = effort;
    }
    if let Some(layout) = args.layout {
        cfg.layout = layout;
    }
    if let Some(look) = args.look {
        cfg.look = look;
    }
    if let Some(motion) = args.motion {
        cfg.motion = motion;
    }
    if args.no_mouse {
        cfg.mouse = false;
    }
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
    fn a_run_can_name_an_address_and_the_variable_of_its_key() {
        let parsed = parse(&[
            "-p",
            "--base-url=http://localhost:9000/v1",
            "--key-env",
            "LAB_KEY",
            "hi",
        ]);
        assert!(
            parsed.is_ok_and(|args| args.base_url.as_deref() == Some("http://localhost:9000/v1")
                && args.key_env.as_deref() == Some("LAB_KEY"))
        );
    }

    #[test]
    fn a_bare_model_id_keeps_the_configured_provider() {
        let parsed = parse(&["--model", "my-model", "-p", "hi"]);
        assert!(parsed.is_ok_and(|args| args.model.as_deref() == Some("my-model")));
    }

    #[test]
    fn a_refused_key_is_not_repeated() {
        let said = parse(&["--api-key=secret"]).err().unwrap_or_default();
        assert!(!said.contains("secret"), "{said}");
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
            (&["--model", "lab/"], "provider/id"),
            (&["--model", "/model"], "provider/id"),
            (&["--model", "/"], "provider/id"),
            (&["-m", "lab/"], "provider/id"),
            (&["-r", "a", "--resume=b"], "may only be given once"),
            (&["-p", ""], "needs a prompt string"),
            (&["-p", "  "], "needs a prompt string"),
            (&["--yes=1"], "does not take a value"),
            (&["--base-url"], "needs an address"),
            (&["--key-env", "a b"], "name of an environment variable"),
            (&["--api-key", "secret"], "--key-env"),
            (&["--api-key=secret"], "--key-env"),
        ];
        for (raw, needle) in cases {
            let said = parse(raw).err().unwrap_or_default();
            assert!(said.contains(needle), "{raw:?}: {said}");
        }
    }
}
