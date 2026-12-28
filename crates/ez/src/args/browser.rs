//! What `ez browser` takes.

use std::path::PathBuf;
use std::time::Duration;

use ez_browser::{Files, Options};

use super::CliAction;
use super::parse::take_value;
use crate::output::HELP_BROWSER;

/// How long a page may be silent when the user says nothing. Less than MCP clients wait, so that they hear why.
const BROWSER_TIME: Duration = Duration::from_secs(30);

/// Reads what stands after `browser`. Every other option of `ez` means nothing to it.
pub(super) fn parse_browser(raw: &[String]) -> Result<CliAction, String> {
    #[cfg(windows)]
    if let [keep, program, profile] = raw
        && keep == "keep"
    {
        return Ok(CliAction::KeepBrowser(program.into(), profile.into()));
    }
    let mut options = Options {
        program: None,
        time: Some(BROWSER_TIME),
        files: Files::Closed,
    };
    let mut i = 0;
    while i < raw.len() {
        let token = raw[i].as_str();
        let (name, inline) = token
            .split_once('=')
            .map_or((token, None), |(name, value)| (name, Some(value)));
        match name {
            "--help" | "-h" => return Ok(CliAction::Help(HELP_BROWSER)),
            "--files" if inline.is_none() => options.files = Files::Open,
            "--browser" => options.program = Some(PathBuf::from(take_value(name, inline, raw, &mut i, "a program")?)),
            "--time" => {
                let value = take_value(name, inline, raw, &mut i, "a number of seconds")?;
                let seconds: u64 = value
                    .parse()
                    .map_err(|_| format!("--time needs a number of seconds, not {value}"))?;
                options.time = (seconds > 0).then(|| Duration::from_secs(seconds));
            }
            _ => return Err(format!("unexpected argument `{token}`; run `ez browser --help`")),
        }
        i += 1;
    }
    Ok(CliAction::Browser(options))
}
