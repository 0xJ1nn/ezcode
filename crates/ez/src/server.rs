//! `ez server` and `ez server stop`.

use std::io::{BufReader, ErrorKind, Read};

use anyhow::{Context, Result};
use ez_client::{Place, Program, Stream, greet, read};
use ez_protocol::{Hello, SessionStatus, WIRE, Wants, Welcome};
use ez_tui::kit::tilde;

use crate::args::ServerAction;
use crate::output;

const NONE: &str = "the background server is not running; ez starts it automatically";
const STOP_NONE: &str = "the background server is not running";

/// Shows, stops or runs the background server.
pub(crate) fn server(wanted: ServerAction) -> Result<()> {
    let Some(dir) = Place::folder() else {
        anyhow::bail!("there is no home folder to keep the server's files in");
    };
    let place = Place::open(&dir)?;
    match wanted {
        ServerAction::Status => status(&place),
        ServerAction::Stop => stop(&place),
        ServerAction::Run => Ok(ez_server::run(&place)?),
    }
}

/// Prints what the server is doing.
fn status(place: &Place) -> Result<()> {
    let Some((welcome, mut reader)) = reach(place, Wants::Status)? else {
        output::line(NONE)?;
        return Ok(());
    };
    output::line(&format!(
        "background server · ez {} · pid {}",
        welcome.version, welcome.pid
    ))?;
    if welcome.wire != WIRE {
        output::line("  a different version of ez; it stops when its current turns finish")?;
        return Ok(());
    }
    let sessions: Vec<SessionStatus> = read(&mut reader)?;
    for session in &sessions {
        let doing = match session {
            SessionStatus { asks: true, .. } => "needs you",
            SessionStatus { at_work: true, .. } => "working",
            SessionStatus { .. } => "open",
        };
        let folder = tilde(&session.cwd.display().to_string());
        output::line(&format!(
            "  {doing:<10} {} · {folder}",
            ez_core::visible_text(&session.title)
        ))?;
    }
    if sessions.is_empty() {
        output::line("  no sessions")?;
    }
    Ok(())
}

/// Ends the server and waits until it has. Turns that run are stopped; their sessions stay on disk.
fn stop(place: &Place) -> Result<()> {
    let Some((_, mut reader)) = reach(place, Wants::Stop)? else {
        output::line(STOP_NONE)?;
        return Ok(());
    };
    // The connection closes when the last session has ended.
    let _ = reader.read_to_end(&mut Vec::new());
    output::line("stopped")?;
    Ok(())
}

/// Reaches the server. None when there is none, which is not the same as one that does not answer.
fn reach(place: &Place, wants: Wants) -> Result<Option<(Welcome, BufReader<Stream>)>> {
    let Program { path, stamp } = Program::this()?;
    let hello = Hello {
        wire: WIRE,
        program: path,
        stamp,
        wants,
    };
    match greet(place, &hello) {
        Ok(answer) => Ok(Some(answer)),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => Ok(None),
        Err(error) => Err(error).context("the background server does not respond"),
    }
}
