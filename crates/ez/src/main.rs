//! The ezCODE command: its arguments, the full-screen terminal UI, print mode, and JSON mode.

mod args;
mod branch;
mod changes_view;
mod clipboard;
mod commands;
mod first_screen;
mod headless;
mod host;
mod import;
mod link;
mod model_servers;
mod output;
mod provider_key;
mod providers;
mod rewind_view;
mod saved_keys;
mod saved_sessions;
#[cfg(unix)]
mod server;
mod tools_adapter;
mod tui_session;
mod update;

use std::hash::{BuildHasher, RandomState};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use ez_core::{Config, Loaded};
use ez_models::ModelEntry;
use ez_protocol::{Event, ModelId};
use ez_tui::app::TuiEnd;
use ez_tui::store::HomeScene;
use ez_tui::store::setup::Step;
use ez_tui::{AppState, Screen, SessionAction, UiAction, run_tui_with_bridge};

use crate::args::{CliAction, CliArgs, ServerAction, apply_overrides, parse_args};
use crate::commands::DoctorOutcome;
use crate::first_screen::first_screen;
use crate::import::Consent;

/// How a run ended, when the process should exit without an error message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// Exit 0.
    Done,
    /// Exit 1 after printing the failing report.
    Failed,
}

fn main() -> ExitCode {
    let raw = match std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(raw) => raw,
        Err(_) => {
            output::error_line("ez: arguments must be valid UTF-8");
            return ExitCode::from(2);
        }
    };
    let parsed = match parse_args(&raw) {
        Ok(parsed) => parsed,
        Err(message) => {
            output::error_line(&format!("ez: {message}"));
            return ExitCode::from(2);
        }
    };
    match run(parsed) {
        Ok(Outcome::Done) => ExitCode::SUCCESS,
        Ok(Outcome::Failed) => ExitCode::FAILURE,
        Err(error) => report(error),
    }
}

fn report(error: anyhow::Error) -> ExitCode {
    if let Some(code) = headless::interrupted_code(&error) {
        return ExitCode::from(code);
    }
    if output::is_broken_pipe(&error) {
        return ExitCode::SUCCESS;
    }
    output::error_line(&format!("ez: {}", ez_core::visible_text(&format!("{error:#}"))));
    ExitCode::FAILURE
}

fn current_folder() -> anyhow::Result<PathBuf> {
    std::env::current_dir().context("cannot read the current folder")
}

fn run(args: CliArgs) -> anyhow::Result<Outcome> {
    match args.action.clone() {
        CliAction::Version => {
            output::line(&format!("ez {}", env!("CARGO_PKG_VERSION")))?;
            Ok(Outcome::Done)
        }
        CliAction::Help(text) => {
            output::text(text)?;
            Ok(Outcome::Done)
        }
        CliAction::Schema => {
            output::line(&serde_json::to_string_pretty(&Config::json_schema())?)?;
            Ok(Outcome::Done)
        }
        CliAction::Doctor => {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let outcome = commands::print_doctor(&cwd)?;
            Ok(match outcome {
                DoctorOutcome::Healthy => Outcome::Done,
                DoctorOutcome::Failed => Outcome::Failed,
            })
        }
        CliAction::Update => {
            let runtime = tokio::runtime::Runtime::new()?;
            let said = runtime.block_on(update::update())?;
            output::line(&said)?;
            Ok(Outcome::Done)
        }
        CliAction::Import { dry_run } => {
            let cwd = current_folder()?;
            let consent = match (dry_run, args.yes) {
                (true, _) => Consent::DryRun,
                (false, true) => Consent::Given,
                (false, false) => Consent::Ask,
            };
            import::import(&import::Places::of(cwd), consent)?;
            Ok(Outcome::Done)
        }
        CliAction::Server(wanted) => {
            run_server(wanted)?;
            Ok(Outcome::Done)
        }
        CliAction::Print(prompt) => run_headless(args, prompt, headless::Output::Text),
        CliAction::Json(prompt) => run_headless(args, prompt, headless::Output::Events),
        CliAction::Setup | CliAction::Tui => run_tui(args),
    }
}

fn run_headless(args: CliArgs, prompt: String, mode: headless::Output) -> anyhow::Result<Outcome> {
    let resume = match &args.resume {
        Some(id) => Some(headless::load_session(id)?),
        None => None,
    };
    let cwd = match &resume {
        Some(resume) => resume.cwd.clone(),
        None => current_folder()?,
    };
    let Loaded {
        config: mut cfg,
        ignored,
    } = Config::load(Config::user_path().as_deref(), &cwd)?;
    if !ignored.is_empty() {
        output::error_line(&format!("ez: {}", ignored_note(&ignored)));
    }
    let resumed_model = resume.as_ref().and_then(resumed_model);
    apply_overrides(&mut cfg, &args, resumed_model.as_ref());
    let model_override = args.model.as_ref().map(|_| ModelId {
        provider: cfg.provider.clone(),
        id: cfg.model.clone(),
    });
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(headless::run_headless(headless::Request {
        cfg: &cfg,
        cwd: &cwd,
        prompt: &prompt,
        output: mode,
        allow_trusted: args.yes,
        no_session: args.no_session,
        resume: resume.as_ref(),
        model_override,
        effort: args.effort,
    }))?;
    Ok(Outcome::Done)
}

fn run_tui(args: CliArgs) -> anyhow::Result<Outcome> {
    let cwd = current_folder()?;
    let Loaded { config: cfg, ignored } = Config::load(Config::user_path().as_deref(), &cwd)?;
    if !ignored.is_empty() {
        output::error_line(&format!("ez: {}", ignored_note(&ignored)));
    }
    let saved = cfg.clone();
    let (start, step) = if matches!(args.action, CliAction::Setup) {
        (Screen::Onboarding, Step::Look)
    } else if args.resume.is_some() {
        (Screen::Session, Step::Look)
    } else {
        first_screen(&cfg, &ez_tools::Environment::current())
    };
    launch_tui(Launch {
        start,
        step,
        cfg,
        saved,
        cwd: &cwd,
        resume_id: args.resume.clone().filter(|_| start == Screen::Session),
        ignored: &ignored,
        args: &args,
    })?;
    Ok(Outcome::Done)
}

#[cfg(unix)]
fn run_server(wanted: ServerAction) -> anyhow::Result<()> {
    let (Some(dir), Some(shelf)) = (link::server_dir(), link::shelf_path()) else {
        anyhow::bail!("there is no home folder to keep the server's files in");
    };
    let place = server::Place::open(&dir)?;
    match wanted {
        ServerAction::Status => server::status(&place),
        ServerAction::Stop => server::stop(&place),
        ServerAction::Run => server::run(&place, shelf),
    }
}

#[cfg(not(unix))]
fn run_server(wanted: ServerAction) -> anyhow::Result<()> {
    match wanted {
        ServerAction::Run => {
            anyhow::bail!("there is no background server on this system yet; sessions run while ez is open")
        }
        ServerAction::Status | ServerAction::Stop => {
            output::line("the background server is not running")?;
            Ok(())
        }
    }
}

/// Tells the user what a project asked for and did not get.
fn ignored_note(keys: &[&str]) -> String {
    format!(
        "this project's config sets {}, which only your own config may; ignored",
        keys.join(", ")
    )
}

fn resumed_model(resume: &headless::Resume) -> Option<ModelId> {
    resume.events.iter().rev().find_map(|event| {
        if let Event::SessionStarted { model, .. } | Event::ModelSwitched { model, .. } = event {
            Some(model.clone())
        } else {
            None
        }
    })
}

/// What the screen opens with.
struct Launch<'a> {
    start: Screen,
    /// Where setup starts, when that is what opens.
    step: Step,
    cfg: Config,
    saved: Config,
    cwd: &'a Path,
    resume_id: Option<String>,
    ignored: &'a [&'static str],
    args: &'a CliArgs,
}

fn launch_tui(launch: Launch<'_>) -> anyhow::Result<()> {
    if !has_terminal() {
        anyhow::bail!("this needs a terminal; to run one prompt without it, use ez -p \"<prompt>\"");
    }
    let Launch {
        start,
        step,
        mut cfg,
        saved,
        cwd,
        resume_id,
        ignored,
        args,
    } = launch;
    let resumed_model = match &resume_id {
        Some(id) => resumed_model(&headless::load_session(id)?),
        None => None,
    };
    apply_overrides(&mut cfg, args, resumed_model.as_ref());
    let model_override = args.model.as_ref().map(|_| ModelId {
        provider: cfg.provider.clone(),
        id: cfg.model.clone(),
    });
    let mut state = AppState::new(
        start,
        ez_tui::kit::tilde(&cwd.display().to_string()),
        ModelId {
            provider: cfg.provider.clone(),
            id: cfg.model.clone(),
        },
    );
    // The standard library seeds its hasher at random, which is all the chance a picture needs.
    state.scene = HomeScene::new(RandomState::new().hash_one(()));
    state.look = cfg.look;
    state.motion = cfg.motion;
    state.layout_mode = cfg.layout;
    state.mouse_enabled = cfg.mouse;
    state.timestamps = cfg.timestamps;
    state.onboarded = cfg.onboarded;
    state.provider_configs = cfg.providers.clone();
    if let Some(address) = cfg.base_url.as_deref().filter(|address| !address.trim().is_empty())
        && !cfg.provider.is_empty()
    {
        let entry = state.provider_configs.entry(cfg.provider.clone()).or_default();
        entry.base_url.get_or_insert_with(|| address.to_owned());
    }
    state.styles = cfg.styles.clone();
    state.view.mode = cfg.permissions.mode;
    state.now_unix = ez_core::clock::unix_secs();
    state.utc_offset = utc_offset();
    state.default_mode = cfg.permissions.mode;
    state.while_working = cfg.while_working;
    state.effort = cfg.effort;
    state.sandbox = cfg.permissions.sandbox;
    if start == Screen::Onboarding {
        state.open_setup_at(step);
    }
    state.panels.left = cfg.left_panel;
    state.panels.right = cfg.right_panel;
    if !cfg.model.is_empty() {
        state.own_model = Some(ModelEntry {
            provider: cfg.provider.clone(),
            id: cfg.model.clone(),
            label: cfg.model.clone(),
            address: None,
            format: None,
            context_window: cfg.context_window.unwrap_or(0),
            input_per_million: None,
            output_per_million: None,
            cache_read_per_million: None,
            cache_write_per_million: None,
            local: false,
            supports_tools: true,
            max_input: None,
            reads_images: None,
            max_output: None,
            thinks: ez_models::Thinks::default(),
            released: None,
        });
    }
    state.view.branch = branch::branch(cwd);
    if let Some(id) = &resume_id {
        state.open_session(id);
        if let Some(model) = model_override {
            state.push_action(UiAction::Session(id.clone(), SessionAction::SwitchModel(model)));
        }
    }
    if !ignored.is_empty() {
        state.toast = Some(("project config limited".to_owned(), Some(ignored_note(ignored)), true));
    }
    state.keep_own_model();
    let (bridge, link) = link::open(host::Start {
        cfg,
        saved,
        cwd: cwd.to_path_buf(),
        env: ez_tools::Environment::current(),
        opens_left: start == Screen::Home,
    });
    let end = run_tui_with_bridge(&mut state, bridge);
    let printed = match &end {
        Ok(TuiEnd::Quit(recap)) => output::text(recap),
        Ok(TuiEnd::Signal(_)) | Err(_) => Ok(()),
    };
    // The screen is gone; what the user did last still reaches the sessions before the shell comes back.
    let _ = link.join();
    printed?;
    match end? {
        TuiEnd::Quit(_) => Ok(()),
        TuiEnd::Signal(number) => Err(headless::Interrupted::Screen(number).into()),
    }
}

/// Whether there is a screen to draw on and a keyboard to read. Keys can come from the terminal even when
/// something is piped in.
fn has_terminal() -> bool {
    std::io::stdout().is_terminal() && (std::io::stdin().is_terminal() || std::fs::File::open("/dev/tty").is_ok())
}

/// Seconds the local time is ahead of UTC, as the system's own `date` knows it.
#[cfg(windows)]
fn utc_offset() -> i64 {
    ez_sandbox::win_time::utc_offset_seconds()
}

#[cfg(not(windows))]
fn utc_offset() -> i64 {
    let output = std::process::Command::new("date").arg("+%z").output();
    let zone = output.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    let hours_minutes = zone.ok().and_then(|zone| zone.parse::<i64>().ok()).unwrap_or(0);
    (hours_minutes / 100 * 60 + hours_minutes % 100) * 60
}
