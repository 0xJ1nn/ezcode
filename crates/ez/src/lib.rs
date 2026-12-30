//! The ezCODE command: its arguments, the full-screen terminal UI, print mode, and JSON mode.

mod args;
mod browser;
mod clipboard;
mod commands;
mod errands;
mod first_screen;
mod headless;
mod hooks;
mod import;
mod latest_session;
mod link;
mod local_time;
mod mcp;
mod mcp_sign_in;
mod output;
mod program;
mod server;
mod skills;
mod update;
mod usage_cmd;

use std::hash::{BuildHasher, RandomState};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use ez_core::Loaded;
use ez_protocol::{Config, ModelEntry, ModelId, SessionAction, UiAction};
use ez_tui::app::TuiEnd;
use ez_tui::store::{HomeScene, SetupRow};
use ez_tui::{AppState, Screen, run_tui_with_bridge};

use crate::args::{CliAction, CliArgs, apply_overrides, parse_args};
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

/// Runs the command-line program and returns its exit code.
pub fn run_main() -> ExitCode {
    #[cfg(target_os = "linux")]
    if let Some(code) = ez_sandbox::run_fence(std::env::args_os()) {
        return ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    let program = program::name();
    let raw = match std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(raw) => raw,
        Err(_) => {
            output::error_line(&format!("{program}: arguments must be valid UTF-8"));
            return ExitCode::from(2);
        }
    };
    let parsed = match parse_args(&raw) {
        Ok(parsed) => parsed,
        Err(message) => {
            output::error_line(&format!("{program}: {}", program::message(&message)));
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
    output::error_line(&format!(
        "{}: {}",
        program::name(),
        ez_core::visible_text(&format!("{error:#}"))
    ));
    ExitCode::FAILURE
}

fn current_folder() -> anyhow::Result<PathBuf> {
    std::env::current_dir().context("cannot read the current folder")
}

fn run(args: CliArgs) -> anyhow::Result<Outcome> {
    let uses_folder = matches!(
        args.action,
        CliAction::Tui
            | CliAction::Print(_)
            | CliAction::Json(_)
            | CliAction::Doctor
            | CliAction::Import { .. }
            | CliAction::Setup
    );
    if uses_folder {
        program::enter_cwd(args.cwd.as_deref())?;
    }
    match args.action.clone() {
        CliAction::Version => {
            output::line(&format!("{} {}", program::name(), env!("CARGO_PKG_VERSION")))?;
            Ok(Outcome::Done)
        }
        CliAction::Help(text) => {
            output::text(&program::help(text))?;
            Ok(Outcome::Done)
        }
        CliAction::Usage => {
            usage_cmd::print_usage(args.usage_days.unwrap_or(7))?;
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
        CliAction::Mcp(wanted) => {
            mcp::mcp(&current_folder()?, &wanted, args.yes)?;
            Ok(Outcome::Done)
        }
        CliAction::Hooks(wanted) => {
            hooks::hooks(&current_folder()?, wanted, args.yes)?;
            Ok(Outcome::Done)
        }
        CliAction::Browser(options) => {
            browser::browser(options)?;
            Ok(Outcome::Done)
        }
        #[cfg(windows)]
        CliAction::KeepBrowser(program, profile) => {
            ez_browser::keep(&program, &profile)?;
            Ok(Outcome::Done)
        }
        CliAction::Skills(wanted) => {
            skills::skills(&current_folder()?, wanted, args.yes)?;
            Ok(Outcome::Done)
        }
        CliAction::Server(wanted) => {
            server::server(wanted)?;
            Ok(Outcome::Done)
        }
        CliAction::Print(prompt) => run_headless(args, prompt, headless::Output::Text),
        CliAction::Json(prompt) => run_headless(args, prompt, headless::Output::Events),
        CliAction::Setup | CliAction::Tui => run_tui(args),
    }
}

fn run_headless(args: CliArgs, prompt: String, mode: headless::Output) -> anyhow::Result<Outcome> {
    let folder = current_folder()?;
    let resume = match &args.resume {
        Some(id) => Some(headless::load_session(id)?),
        None if args.resume_latest => match latest_session::latest_session(&folder) {
            Some(id) => Some(headless::load_session(&id)?),
            None => None,
        },
        None => None,
    };
    let cwd = match &resume {
        Some(resume) => resume.cwd.clone(),
        None => folder,
    };
    let Loaded {
        config: mut cfg,
        ignored,
    } = ez_core::load_config(ez_core::user_config_path().as_deref(), &cwd)?;
    if !ignored.is_empty() {
        output::error_line(&format!("ez: {}", ignored_note(&ignored)));
    }
    let resumed_model = resume.as_ref().and_then(latest_session::resumed_model);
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
        allow_trusted: args.yes || args.auto_approve,
        no_session: args.no_session,
        no_agents_md: args.no_agents_md,
        resume: resume.as_ref(),
        model_override,
        effort: args.effort,
    }))?;
    Ok(Outcome::Done)
}

fn run_tui(args: CliArgs) -> anyhow::Result<Outcome> {
    let cwd = current_folder()?;
    let Loaded { config: cfg, ignored } = ez_core::load_config(ez_core::user_config_path().as_deref(), &cwd)?;
    if !ignored.is_empty() {
        output::error_line(&format!("ez: {}", ignored_note(&ignored)));
    }
    let saved = cfg.clone();
    let resume_id = match &args.resume {
        Some(id) => Some(id.clone()),
        None if args.resume_latest => latest_session::latest_session(&cwd),
        None => None,
    };
    let (start, step) = if matches!(args.action, CliAction::Setup) {
        (Screen::Onboarding, SetupRow::Look)
    } else if resume_id.is_some() {
        (Screen::Session, SetupRow::Look)
    } else {
        first_screen(&cfg, &ez_protocol::Environment::current())
    };
    launch_tui(Launch {
        start,
        step,
        cfg,
        saved,
        cwd: &cwd,
        resume_id: resume_id.filter(|_| start == Screen::Session),
        ignored: &ignored,
        args: &args,
    })?;
    Ok(Outcome::Done)
}

/// Tells the user what a project asked for and did not get.
fn ignored_note(keys: &[&str]) -> String {
    format!(
        "this project's config sets {}, which only your own config may; ignored",
        keys.join(", ")
    )
}

/// What the screen opens with.
struct Launch<'a> {
    start: Screen,
    /// Where setup starts, when that is what opens.
    step: SetupRow,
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
        Some(id) => latest_session::resumed_model(&headless::load_session(id)?),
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
    state.utc_offset = local_time::utc_offset();
    state.default_mode = cfg.permissions.mode;
    state.while_working = cfg.while_working;
    state.effort = cfg.effort;
    state.sandbox = cfg.permissions.sandbox;
    if start == Screen::Onboarding {
        state.open_setup_at(step);
    }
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
            thinks: ez_protocol::Thinks::default(),
            released: None,
        });
    }
    state.view.branch = ez_server::branch(cwd);
    if let Some(id) = &resume_id {
        state.open_session(id);
        if let Some(model) = model_override {
            state.push_action(UiAction::Session(id.clone(), SessionAction::SwitchModel(model)));
        }
    }
    args.message.iter().for_each(|text| state.send_first(text));
    if !ignored.is_empty() {
        state.toast = Some(("project config limited".to_owned(), Some(ignored_note(ignored)), true));
    }
    state.keep_own_model();
    let (bridge, link) = link::open(ez_protocol::Start {
        cfg,
        saved,
        cwd: cwd.to_path_buf(),
        env: ez_protocol::Environment::current(),
        opens_left: start == Screen::Home,
        no_agents_md: args.no_agents_md,
        reads_files: false,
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
