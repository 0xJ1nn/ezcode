//! Parses `ez pair [--bind <addr:port>] [--host <host>]`, `ez pair list`, and `ez pair revoke <id>`.

use super::{CliAction, PairAction};
use crate::output::HELP_PAIR;

/// Parses arguments following `pair`.
pub(super) fn parse_pair(raw: &[String]) -> Result<CliAction, String> {
    if let Some(first) = raw.first() {
        match first.as_str() {
            "--help" | "-h" => return Ok(CliAction::Help(HELP_PAIR)),
            "list" => return parse_list(&raw[1..]),
            "revoke" => return parse_revoke(&raw[1..]),
            _ => {}
        }
    }
    parse_start(raw)
}

fn parse_list(rest: &[String]) -> Result<CliAction, String> {
    if let Some(token) = rest.first() {
        if matches!(token.as_str(), "--help" | "-h") {
            return Ok(CliAction::Help(HELP_PAIR));
        }
        return Err(format!("unexpected argument `{token}`; run `ez pair --help`"));
    }
    Ok(CliAction::Pair(PairAction::List))
}

fn parse_revoke(rest: &[String]) -> Result<CliAction, String> {
    let mut device_id = None;
    for token in rest {
        match token.as_str() {
            "--help" | "-h" => return Ok(CliAction::Help(HELP_PAIR)),
            other if other.starts_with('-') => {
                return Err(format!(
                    "unknown option `{other}` for `ez pair revoke`; run `ez pair --help`"
                ));
            }
            other if device_id.is_none() => device_id = Some(other.to_owned()),
            other => return Err(format!("unexpected argument `{other}`; run `ez pair --help`")),
        }
    }
    let device_id = device_id.ok_or_else(|| "name a device id to revoke; `ez pair list` lists them".to_owned())?;
    Ok(CliAction::Pair(PairAction::Revoke(device_id)))
}

fn parse_start(raw: &[String]) -> Result<CliAction, String> {
    let mut bind = None;
    let mut host = None;
    let mut i = 0;
    while i < raw.len() {
        let token = raw[i].as_str();
        if matches!(token, "--help" | "-h") {
            return Ok(CliAction::Help(HELP_PAIR));
        }
        let (flag, inline) = token.split_once('=').map_or((token, None), |(f, v)| (f, Some(v)));
        match flag {
            "--bind" => {
                if bind.is_some() {
                    return Err("`--bind` may only be given once".to_owned());
                }
                bind = Some(take_opt(
                    "--bind",
                    inline,
                    raw,
                    &mut i,
                    "an address such as 127.0.0.1:49210",
                )?);
            }
            "--host" => {
                if host.is_some() {
                    return Err("`--host` may only be given once".to_owned());
                }
                host = Some(take_opt("--host", inline, raw, &mut i, "a hostname or IP address")?);
            }
            other => {
                return Err(format!(
                    "unknown argument `{other}` for `ez pair`; run `ez pair --help`"
                ));
            }
        }
        i += 1;
    }
    Ok(CliAction::Pair(PairAction::Start { bind, host }))
}

fn take_opt(flag: &str, inline: Option<&str>, raw: &[String], i: &mut usize, needs: &str) -> Result<String, String> {
    let value = match inline {
        Some(value) => value.to_owned(),
        None => {
            let next = raw.get(*i + 1).ok_or_else(|| format!("{flag} needs {needs}"))?;
            if next.starts_with('-') && next.len() > 1 {
                return Err(format!("{flag} needs {needs}"));
            }
            *i += 1;
            next.clone()
        }
    };
    if value.trim().is_empty() {
        return Err(format!("{flag} needs {needs}"));
    }
    Ok(value)
}
