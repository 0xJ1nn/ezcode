//! The ezCODE command: its arguments, the full-screen terminal UI, print mode, and JSON mode.

mod args;
mod branch;
mod changes_view;
mod clipboard;
mod commands;
mod headless;
mod host;
mod import;
mod link;
mod providers;
mod rewind_view;
mod saved_sessions;
#[cfg(unix)]
mod server;
mod tools_adapter;
mod tui_session;
mod update;

use std::process::ExitCode;
use std::time::Instant;

use ez_core::{Config, Loaded};
use ez_models::ModelEntry;
use ez_protocol::ModelId;
use ez_tui::{AppState, Screen, render_offscreen, run_tui_with_bridge};

use crate::args::{CliAction, ServerAction, help_text, parse_args};
use crate::import::Consent;

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let parsed = match parse_args(&raw) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("ez: {message}");
            return ExitCode::from(2);
        }
    };
    match run(parsed) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ez: {}", ez_core::visible_text(&error.to_string()));
            ExitCode::FAILURE
        }
    }
}

fn run(args: args::CliArgs) -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    // These need no config, so a mistake in it does not keep them from running.
    match &args.action {
        CliAction::Version => println!("ez {}", env!("CARGO_PKG_VERSION")),
        CliAction::Help => print!("{}", help_text()),
        CliAction::Schema => println!("{}", serde_json::to_string_pretty(&Config::json_schema())?),
        CliAction::Doctor => return commands::print_doctor(&cwd),
        CliAction::Update => println!("{}", tokio::runtime::Runtime::new()?.block_on(update::update())?),
        CliAction::Import { dry_run } => {
            let consent = match (dry_run, args.yes) {
                (true, _) => Consent::DryRun,
                (false, true) => Consent::Given,
                (false, false) => Consent::Ask,
            };
            return import::import(&import::Places::of(cwd), consent);
        }
        CliAction::Server(wanted) => return run_server(*wanted),
        CliAction::BenchSmoke | CliAction::Print(_) | CliAction::Json(_) | CliAction::Setup | CliAction::Tui => {
            return run_with_config(args, &cwd);
        }
    }
    Ok(())
}

fn run_with_config(args: args::CliArgs, cwd: &std::path::Path) -> anyhow::Result<()> {
    let Loaded {
        config: mut cfg,
        ignored,
    } = Config::load(Config::user_path().as_deref(), cwd)?;
    if !ignored.is_empty() {
        eprintln!("ez: {}", ignored_note(&ignored));
    }
    let saved = cfg.clone();
    apply_overrides(&mut cfg, &args);
    match args.action {
        CliAction::Version
        | CliAction::Help
        | CliAction::Schema
        | CliAction::Doctor
        | CliAction::Update
        | CliAction::Import { .. }
        | CliAction::Server(_) => Ok(()),
        CliAction::BenchSmoke => {
            run_bench_smoke(&cfg, cwd);
            Ok(())
        }
        CliAction::Print(prompt) => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(headless::run_headless(
                &cfg,
                cwd,
                &prompt,
                headless::Output::Text,
                args.yes,
            ))
        }
        CliAction::Json(prompt) => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(headless::run_headless(
                &cfg,
                cwd,
                &prompt,
                headless::Output::Events,
                args.yes,
            ))
        }
        CliAction::Setup => launch_tui(Launch {
            start: Screen::Onboarding,
            cfg,
            saved,
            cwd,
            mouse: !args.no_mouse,
            resume_id: None,
            ignored: &ignored,
        }),
        CliAction::Tui => {
            let start = if args.resume.is_some() {
                Screen::Session
            } else if cfg.onboarded {
                Screen::Home
            } else {
                Screen::Intro
            };
            launch_tui(Launch {
                start,
                cfg,
                saved,
                cwd,
                mouse: !args.no_mouse,
                resume_id: args.resume,
                ignored: &ignored,
            })
        }
    }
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
fn run_server(_: ServerAction) -> anyhow::Result<()> {
    anyhow::bail!("there is no background server on this system yet; sessions run while ez is open")
}

/// Tells the user what a project asked for and did not get.
fn ignored_note(keys: &[&str]) -> String {
    format!(
        "this project's config sets {}, which only your own config may; ignored",
        keys.join(", ")
    )
}

fn apply_overrides(cfg: &mut Config, args: &args::CliArgs) {
    if let Some(model_str) = &args.model {
        if let Some((provider, id)) = model_str.split_once('/') {
            if cfg.provider != provider {
                cfg.base_url = None;
            }
            cfg.provider = provider.to_owned();
            cfg.model = id.to_owned();
        } else {
            cfg.model = model_str.clone();
        }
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

/// What the screen opens with.
struct Launch<'a> {
    start: Screen,
    cfg: Config,
    saved: Config,
    cwd: &'a std::path::Path,
    mouse: bool,
    resume_id: Option<String>,
    ignored: &'a [&'static str],
}

fn launch_tui(launch: Launch<'_>) -> anyhow::Result<()> {
    let Launch {
        start,
        cfg,
        saved,
        cwd,
        mouse,
        resume_id,
        ignored,
    } = launch;
    let mut state = AppState::new(
        start,
        ez_tui::kit::tilde(&cwd.display().to_string()),
        ModelId {
            provider: cfg.provider.clone(),
            id: cfg.model.clone(),
        },
    );
    state.look = cfg.look;
    state.motion = cfg.motion;
    state.layout_mode = cfg.layout;
    state.mouse_enabled = mouse && cfg.mouse;
    state.timestamps = cfg.timestamps;
    state.onboarded = cfg.onboarded;
    state.styles = cfg.styles.clone();
    state.view.mode = cfg.permissions.mode;
    state.now_unix = ez_core::clock::unix_secs();
    state.utc_offset = utc_offset();
    state.default_mode = cfg.permissions.mode;
    state.while_working = cfg.while_working;
    state.effort = cfg.effort;
    state.sandbox = cfg.permissions.sandbox;
    if start == Screen::Onboarding {
        state.open_setup();
    }
    state.panels.left = cfg.left_panel;
    state.panels.right = cfg.right_panel;
    if !cfg.model.is_empty() {
        state.own_model = Some(ModelEntry {
            provider: cfg.provider.clone(),
            id: cfg.model.clone(),
            label: cfg.model.clone(),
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
        });
    }
    state.view.branch = branch::branch(cwd);
    if let Some(id) = &resume_id {
        state.open_session(id);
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
    let recap = run_tui_with_bridge(&mut state, bridge, mouse)?;
    print!("{recap}");
    // The screen is gone; what the user did last still reaches the sessions before the shell comes back.
    let _ = link.join();
    Ok(())
}

/// Seconds the local time is ahead of UTC, as the system's own `date` knows it.
fn utc_offset() -> i64 {
    let output = std::process::Command::new("date").arg("+%z").output();
    let zone = output.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    let hours_minutes = zone.ok().and_then(|zone| zone.parse::<i64>().ok()).unwrap_or(0);
    (hours_minutes / 100 * 60 + hours_minutes % 100) * 60
}

fn run_bench_smoke(cfg: &Config, cwd: &std::path::Path) {
    let t0 = Instant::now();
    let mut state = AppState::new(
        Screen::Session,
        ez_tui::kit::tilde(&cwd.display().to_string()),
        ModelId {
            provider: cfg.provider.clone(),
            id: cfg.model.clone(),
        },
    );
    let cells = render_offscreen(&mut state, 120, 40);
    let first_frame_us = t0.elapsed().as_micros();
    let t1 = Instant::now();
    for step in 0..50_u64 {
        state.tick_ms = step * 80;
        let _ = render_offscreen(&mut state, 120, 40);
    }
    let frame_avg_us = t1.elapsed().as_micros() / 50;
    println!("cells={cells}");
    println!("first_frame_us={first_frame_us}");
    println!("frame_render_avg_us={frame_avg_us}");
}
