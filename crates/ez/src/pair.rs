//! `ez pair`, `ez pair list`, and `ez pair revoke <id>`.

use std::io::{ErrorKind, Write};
use std::sync::Arc;

use anyhow::{Context, Result};
use ez_client::{Place, Program, call, greet, read};
use ez_core::KeychainStore;
use ez_protocol::{Hello, PairCommand, PairResponse, PairedDevice, WIRE, Wants, line};
use ez_server::{PairRegistry, host_display_name};

use crate::args::PairAction;
use crate::output;

/// Starts a remote pairing window, lists paired devices, or revokes one immediately.
pub(crate) fn pair(wanted: PairAction) -> Result<()> {
    match wanted {
        PairAction::Start { bind, host } => start(bind, host),
        PairAction::List => list(),
        PairAction::Revoke(device_id) => revoke(&device_id),
    }
}

fn start(bind: Option<String>, host: Option<String>) -> Result<()> {
    let response = send_to_server(PairCommand::Start { bind, host }, true)?;
    match response {
        PairResponse::Started { payload, uri } => {
            output::line(&format!("Pair URI: {uri}"))?;
            output::line(&format!("Host:     {}:{}", payload.host, payload.port))?;
            output::line(&format!("Code:     {}", payload.code))?;
            output::line(&format!("FP:       {}", payload.fingerprint))?;
            output::line("Single-use code active for 5 minutes. Stop the listener anytime with `ez server stop`.")?;
            Ok(())
        }
        PairResponse::Error { message } => anyhow::bail!("{message}"),
        other => anyhow::bail!("unexpected response from background server: {other:?}"),
    }
}

fn list() -> Result<()> {
    let devices = match try_server(PairCommand::List)? {
        Some(PairResponse::Devices { devices }) => devices,
        Some(PairResponse::Error { message }) => anyhow::bail!("{message}"),
        Some(other) => anyhow::bail!("unexpected response from background server: {other:?}"),
        None => local_registry().list_devices().context("cannot read paired devices")?,
    };
    print_devices(&devices)
}

fn revoke(device_id: &str) -> Result<()> {
    let removed = match try_server(PairCommand::Revoke {
        device_id: device_id.to_owned(),
    })? {
        Some(PairResponse::Revoked { removed, .. }) => removed,
        Some(PairResponse::Error { message }) => anyhow::bail!("{message}"),
        Some(other) => anyhow::bail!("unexpected response from background server: {other:?}"),
        None => local_registry()
            .revoke_device(device_id)
            .context("cannot revoke paired device")?,
    };
    if removed {
        output::line(&format!("revoked {device_id}"))?;
    } else {
        output::line(&format!("no paired device named {device_id}"))?;
    }
    Ok(())
}

fn print_devices(devices: &[PairedDevice]) -> Result<()> {
    if devices.is_empty() {
        output::line("no paired devices")?;
        return Ok(());
    }
    for device in devices {
        let seen = device.last_seen.as_deref().unwrap_or("never");
        output::line(&format!(
            "{}  {}  paired {}  last seen {}",
            device.id,
            ez_core::visible_text(&device.name),
            device.created_at,
            seen
        ))?;
    }
    Ok(())
}

fn local_registry() -> PairRegistry {
    PairRegistry::new(Arc::new(KeychainStore), host_display_name())
}

fn server_place() -> Result<Place> {
    let Some(dir) = Place::folder() else {
        anyhow::bail!("there is no home folder to keep the server's files in");
    };
    Ok(Place::open(&dir)?)
}

fn try_server(command: PairCommand) -> Result<Option<PairResponse>> {
    let place = server_place()?;
    let Program { path, stamp } = Program::this()?;
    let hello = Hello {
        wire: WIRE,
        program: path,
        stamp,
        wants: Wants::Pair,
    };
    let (welcome, mut reader) = match greet(&place, &hello) {
        Ok(answer) => answer,
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => return Ok(None),
        Err(error) => return Err(error).context("the background server does not respond"),
    };
    if welcome.wire != WIRE {
        anyhow::bail!(
            "the running background server is from a different version of ez; restart it with `ez server stop`"
        );
    }
    reader.get_mut().write_all(&line(&command)?)?;
    Ok(Some(read(&mut reader)?))
}

fn send_to_server(command: PairCommand, auto_start: bool) -> Result<PairResponse> {
    if !auto_start && let Some(response) = try_server(command.clone())? {
        return Ok(response);
    }
    let place = server_place()?;
    let Program { path, stamp } = Program::this()?;
    let hello = Hello {
        wire: WIRE,
        program: path.clone(),
        stamp,
        wants: Wants::Pair,
    };
    let (welcome, mut reader) = call(&place, &path, &hello).context("could not reach the background server")?;
    if welcome.wire != WIRE {
        anyhow::bail!(
            "the running background server is from a different version of ez; restart it with `ez server stop`"
        );
    }
    reader.get_mut().write_all(&line(&command)?)?;
    Ok(read(&mut reader)?)
}
