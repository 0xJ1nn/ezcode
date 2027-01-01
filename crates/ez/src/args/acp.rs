//! What `ez acp` takes.

use super::CliAction;
use crate::output::HELP_ACP;

/// Reads what stands after `acp`. An editor adds `--setup` to open setup in a terminal.
pub(super) fn parse_acp(raw: &[String]) -> Result<CliAction, String> {
    let words: Vec<&str> = raw.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => Ok(CliAction::Acp),
        ["--setup"] => Ok(CliAction::SetupForEditor),
        ["--help" | "-h", ..] => Ok(CliAction::Help(HELP_ACP)),
        [token, ..] => Err(format!("unexpected argument `{token}`; run `ez acp --help`")),
    }
}
