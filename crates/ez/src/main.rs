//! The ezCODE command: its arguments, the full-screen terminal UI, print mode, and JSON mode.

mod args;
mod commands;
mod headless;
mod providers;
mod rewind_view;
mod saved_sessions;
mod tools_adapter;
mod tui_session;
mod tui_worker;

use std::process::ExitCode;
use std::time::Instant;

use ez_core::{Config, Loaded};
use ez_protocol::ModelId;
use ez_tui::{AppState, Screen, render_offscreen, run_tui_with_bridge};

use crate::args::{CliAction, help_text, parse_args};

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
            eprintln!("ez: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: args::CliArgs) -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    let Loaded {
        config: mut cfg,
        ignored,
    } = Config::load(Config::user_path().as_deref(), &cwd)?;
    if !ignored.is_empty() {
        eprintln!("ez: {}", ignored_note(&ignored));
    }
    let saved = cfg.clone();
    apply_overrides(&mut cfg, &args);
    match args.action {
        CliAction::Version => {
            println!("ez {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        CliAction::Help => {
            print!("{}", help_text());
            Ok(())
        }
        CliAction::Schema => {
            println!("{}", serde_json::to_string_pretty(&Config::json_schema())?);
            Ok(())
        }
        CliAction::Doctor => commands::print_doctor(&cwd),
        CliAction::Update => {
            commands::print_update();
            Ok(())
        }
        CliAction::Import => {
            commands::print_import_preview(&cwd);
            Ok(())
        }
        CliAction::BenchSmoke => {
            run_bench_smoke(&cfg, &cwd);
            Ok(())
        }
        CliAction::Print(prompt) => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(headless::run_headless(
                &cfg,
                &cwd,
                &prompt,
                headless::Output::Text,
                args.yes,
            ))
        }
        CliAction::Json(prompt) => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(headless::run_headless(
                &cfg,
                &cwd,
                &prompt,
                headless::Output::Events,
                args.yes,
            ))
        }
        CliAction::Setup => launch_tui(Launch {
            start: Screen::Onboarding,
            cfg,
            saved,
            cwd: &cwd,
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
                cwd: &cwd,
                mouse: !args.no_mouse,
                resume_id: args.resume,
                ignored: &ignored,
            })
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
        cwd.display().to_string(),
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
    state.permission_mode = cfg.permissions.mode;
    state.doctor_rows = commands::collect_doctor_rows(cwd);
    if let Some(cache) = ez_models::default_catalog_cache_path() {
        state.catalog = ez_models::Catalog::load(Some(&cache), None);
    }
    if let Some(dir) = ez_core::session_log::default_sessions_dir()
        && let Ok(store) = ez_core::SessionStore::open(dir)
    {
        state.sessions = saved_sessions::saved_sessions(&store);
    }
    if !ignored.is_empty() {
        state.toast = Some(("project config limited".to_owned(), Some(ignored_note(ignored)), true));
    }
    let bridge = tui_worker::spawn_worker(cfg, saved, cwd.to_path_buf(), resume_id);
    let recap = run_tui_with_bridge(&mut state, bridge, mouse)?;
    print!("{recap}");
    Ok(())
}

fn run_bench_smoke(cfg: &Config, cwd: &std::path::Path) {
    let t0 = Instant::now();
    let mut state = AppState::new(
        Screen::Session,
        cwd.display().to_string(),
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
