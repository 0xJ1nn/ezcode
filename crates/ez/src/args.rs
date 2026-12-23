//! Command-line argument parsing for the `ez` binary (no extra parser dependency).

use ez_core::{LayoutMode, Look, Motion, PermissionMode};
use ez_models::Effort;

/// Top-level command chosen by the user on the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    /// Launch the full-screen terminal UI (default when no subcommand or prompt flag is passed).
    Tui,
    /// Print `ez <version>` and exit 0.
    Version,
    /// Print help text and exit 0.
    Help,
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
    /// Internal benchmark mode reporting startup/frame timings without touching providers.
    BenchSmoke,
}

/// What to do about the background server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerAction {
    /// Print what it is doing.
    Status,
    /// End it.
    Stop,
    /// Be the server. `ez` starts itself this way; it is not in the help.
    Run,
}

/// Parsed CLI options and chosen action.
#[derive(Debug, Clone, PartialEq, Eq)]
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
}

/// Parses raw arguments (excluding `argv[0]`).
pub fn parse_args(raw: &[String]) -> Result<CliArgs, String> {
    let mut args = CliArgs {
        action: CliAction::Tui,
        model: None,
        mode: None,
        effort: None,
        layout: None,
        look: None,
        motion: None,
        no_mouse: false,
        yes: false,
        resume: None,
    };
    let mut i = 0usize;
    while i < raw.len() {
        let item = raw[i].as_str();
        match item {
            "--version" | "-V" => {
                args.action = CliAction::Version;
                return Ok(args);
            }
            "--help" | "-h" => {
                args.action = CliAction::Help;
                return Ok(args);
            }
            "--no-mouse" => args.no_mouse = true,
            "--yes" | "-y" => args.yes = true,
            "-p" | "--print" => {
                i += 1;
                let prompt = raw.get(i).ok_or_else(|| format!("{item} needs a prompt string"))?;
                args.action = CliAction::Print(prompt.clone());
            }
            "--json" => {
                i += 1;
                let prompt = raw.get(i).ok_or_else(|| "--json needs a prompt string".to_owned())?;
                args.action = CliAction::Json(prompt.clone());
            }
            "--model" | "-m" => {
                i += 1;
                let val = raw.get(i).ok_or_else(|| format!("{item} needs provider/model"))?;
                args.model = Some(val.clone());
            }
            "--mode" => {
                i += 1;
                let val = raw
                    .get(i)
                    .ok_or_else(|| "--mode needs ask, build, auto or bypass".to_owned())?;
                args.mode = Some(match val.as_str() {
                    "ask" => PermissionMode::Ask,
                    "build" => PermissionMode::Build,
                    "auto" => PermissionMode::Auto,
                    "bypass" => PermissionMode::Bypass,
                    other => return Err(format!("unknown mode `{other}`; use ask, build, auto or bypass")),
                });
            }
            "--effort" => {
                i += 1;
                let names = Effort::ALL.map(Effort::name).join(", ");
                let val = raw.get(i).ok_or_else(|| format!("--effort needs one of {names}"))?;
                let effort = Effort::from_name(val);
                args.effort = Some(effort.ok_or_else(|| format!("unknown effort `{val}`; use one of {names}"))?);
            }
            "--layout" => {
                i += 1;
                let val = raw
                    .get(i)
                    .ok_or_else(|| "--layout needs auto, compact, or wide".to_owned())?;
                args.layout = Some(match val.as_str() {
                    "auto" => LayoutMode::Auto,
                    "compact" => LayoutMode::Compact,
                    "wide" => LayoutMode::Wide,
                    other => return Err(format!("unknown layout `{other}`; use auto, compact, or wide")),
                });
            }
            "--look" => {
                i += 1;
                let val = raw
                    .get(i)
                    .ok_or_else(|| "--look needs void, paper, mono, or term16".to_owned())?;
                args.look = Some(match val.as_str() {
                    "void" => Look::Void,
                    "paper" => Look::Paper,
                    "mono" => Look::Mono,
                    "term16" => Look::Term16,
                    other => return Err(format!("unknown look `{other}`; use void, paper, mono, or term16")),
                });
            }
            "--motion" => {
                i += 1;
                let val = raw
                    .get(i)
                    .ok_or_else(|| "--motion needs full, calm, or off".to_owned())?;
                args.motion = Some(match val.as_str() {
                    "full" => Motion::Full,
                    "calm" => Motion::Calm,
                    "off" => Motion::Off,
                    other => return Err(format!("unknown motion `{other}`; use full, calm, or off")),
                });
            }
            "-r" | "--resume" => {
                i += 1;
                let val = raw.get(i).ok_or_else(|| format!("{item} needs a session id"))?;
                args.resume = Some(val.clone());
            }
            "doctor" if i == 0 => args.action = CliAction::Doctor,
            "update" if i == 0 => args.action = CliAction::Update,
            "setup" if i == 0 => args.action = CliAction::Setup,
            "import" if i == 0 => args.action = CliAction::Import { dry_run: false },
            "--dry-run" if matches!(args.action, CliAction::Import { .. }) => {
                args.action = CliAction::Import { dry_run: true };
            }
            "server" if i == 0 => args.action = CliAction::Server(ServerAction::Status),
            "stop" if i == 1 && matches!(args.action, CliAction::Server(_)) => {
                args.action = CliAction::Server(ServerAction::Stop);
            }
            "run" if i == 1 && matches!(args.action, CliAction::Server(_)) => {
                args.action = CliAction::Server(ServerAction::Run);
            }
            "schema" if i == 0 => args.action = CliAction::Schema,
            "bench-smoke" if i == 0 => args.action = CliAction::BenchSmoke,
            other => return Err(format!("unknown argument `{other}`; run `ez --help`")),
        }
        i += 1;
    }
    Ok(args)
}

/// Prints concise usage help.
pub fn help_text() -> &'static str {
    "ez — open-source AI coding CLI built in Rust\n\n\
Usage:\n  \
  ez [options]                    Open the full-screen terminal UI\n  \
  ez -p \"<prompt>\"                Run one turn headlessly and print text\n  \
  ez --json \"<prompt>\"            Run one turn and stream JSONL events\n  \
  ez doctor                       Check terminal, config, keychain, and tools\n  \
  ez setup                        Open setup\n  \
  ez import [--dry-run] [--yes]   Import the slash commands of other coding tools, or list them\n  \
  ez update                       Install the newest release\n  \
  ez server [stop]                Show the status of the background server, or stop it\n  \
  ez schema                       Print the config.jsonc JSON Schema\n\n\
Options:\n  \
  -m, --model <provider/id>       Override model\n  \
  --mode <ask|build|auto|bypass>  Override permission mode\n  \
  --effort <off|low|medium|high|xhigh|max>\n                                  \
  How hard the model thinks (medium unless changed)\n  \
  --layout <auto|compact|wide>    Override adaptive layout\n  \
  --look <void|paper|mono|term16> Override colour look\n  \
  --motion <full|calm|off>        Override loader motion\n  \
  -r, --resume <session-id>       Resume an earlier session\n  \
  --no-mouse                      Disable terminal mouse capture\n  \
  -y, --yes                       Allow trusted actions once in headless mode\n  \
  -V, --version                   Print version\n  \
  -h, --help                      Print this help\n"
}
