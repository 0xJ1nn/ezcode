//! Parses `ez login <provider> [--print-url]` and `ez logout <provider>`.

use super::{AuthAction, CliAction, help_text};
use crate::mcp_sign_in::Browser;
use crate::output::{
    HELP_ACP, HELP_BROWSER, HELP_DOCTOR, HELP_HOOKS, HELP_IMPORT, HELP_MCP, HELP_PAIR, HELP_SCHEMA, HELP_SERVER,
    HELP_SETUP, HELP_SKILLS, HELP_UPDATE, HELP_USAGE,
};

/// Returns the subcommand label and help text for `action`.
pub(super) fn command_text(action: &CliAction) -> (&'static str, &'static str) {
    match action {
        CliAction::Doctor => ("doctor", HELP_DOCTOR),
        CliAction::Setup => ("setup", HELP_SETUP),
        CliAction::Import { .. } => ("import", HELP_IMPORT),
        CliAction::Update => ("update", HELP_UPDATE),
        CliAction::Server(_) => ("server", HELP_SERVER),
        CliAction::Pair(_) => ("pair", HELP_PAIR),
        CliAction::Mcp(_) => ("mcp", HELP_MCP),
        CliAction::Hooks(_) => ("hooks", HELP_HOOKS),
        CliAction::Browser(_) => ("browser", HELP_BROWSER),
        #[cfg(windows)]
        CliAction::KeepBrowser(..) => ("browser", HELP_BROWSER),
        CliAction::Skills(_) => ("skills", HELP_SKILLS),
        CliAction::Auth(_) => ("login", HELP_AUTH),
        CliAction::Schema => ("schema", HELP_SCHEMA),
        CliAction::Usage => ("usage", HELP_USAGE),
        CliAction::Acp | CliAction::SetupForEditor => ("acp", HELP_ACP),
        CliAction::Tui | CliAction::Version | CliAction::Help(_) | CliAction::Print(_) | CliAction::Json(_) => {
            ("", help_text())
        }
    }
}

/// Concise help text for `ez login` and `ez logout`.
pub(crate) const HELP_AUTH: &str = "\
Sign in to a model provider, or sign out again.

Usage:
  ez login <provider> [--print-url]
  ez logout <provider>

Providers:
  openai    Sign in with a ChatGPT Plus or Pro plan in your browser (OAuth PKCE)
  google    Open Google AI Studio for a Gemini key or save a Google OAuth token (or custom OAuth client)
";

/// Parses standalone subcommands (`acp`, `browser`, `login`, `logout`) before general flag parsing.
pub(super) fn parse_standalone(raw: &[String]) -> Option<Result<CliAction, String>> {
    let (first, rest) = raw.split_first()?;
    match first.as_str() {
        "acp" => Some(super::acp::parse_acp(rest)),
        "browser" => Some(super::browser::parse_browser(rest)),
        "login" => Some(parse_login(rest)),
        "logout" => Some(parse_logout(rest)),
        "pair" => Some(super::pair::parse_pair(rest)),
        _ => None,
    }
}

/// Parses arguments following `login`.
fn parse_login(raw: &[String]) -> Result<CliAction, String> {
    let mut provider = None;
    let mut browser = Browser::Open;
    for token in raw {
        match token.as_str() {
            "--help" | "-h" => return Ok(CliAction::Help(HELP_AUTH)),
            "--print-url" | "--no-browser" => browser = Browser::Print,
            other if other.starts_with('-') => {
                return Err(format!(
                    "unknown option `{other}` for `ez login`; run `ez login --help`"
                ));
            }
            other if provider.is_none() => provider = Some(other.to_ascii_lowercase()),
            other => return Err(format!("unexpected argument `{other}`; run `ez login --help`")),
        }
    }
    let provider = provider.ok_or_else(|| "name a provider to sign in to, for example `ez login openai`".to_owned())?;
    Ok(CliAction::Auth(AuthAction::Login { provider, browser }))
}

/// Parses arguments following `logout`.
pub(super) fn parse_logout(raw: &[String]) -> Result<CliAction, String> {
    let mut provider = None;
    for token in raw {
        match token.as_str() {
            "--help" | "-h" => return Ok(CliAction::Help(HELP_AUTH)),
            other if other.starts_with('-') => {
                return Err(format!(
                    "unknown option `{other}` for `ez logout`; run `ez logout --help`"
                ));
            }
            other if provider.is_none() => provider = Some(other.to_ascii_lowercase()),
            other => return Err(format!("unexpected argument `{other}`; run `ez logout --help`")),
        }
    }
    let provider =
        provider.ok_or_else(|| "name a provider to sign out of, for example `ez logout openai`".to_owned())?;
    Ok(CliAction::Auth(AuthAction::Logout(provider)))
}
