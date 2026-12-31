//! Parsing long command-line options.

use std::path::PathBuf;

use ez_core::valid_variable;
use ez_protocol::Effort;

use super::parse::{command_text, set_flag, take_value};
use super::prompt::PromptInput;
use super::values::{model_value, once, parse_look, parse_mode, parse_motion};
use super::{CliAction, CliArgs, McpAction};
use crate::mcp_sign_in::Browser;

/// One long option as it was written.
pub(super) struct Long<'a> {
    /// The whole token, including `--`.
    pub(super) token: &'a str,
    /// The name after `--`.
    pub(super) name: &'a str,
    /// The value after `=`, when written that way.
    pub(super) inline: Option<&'a str>,
}

/// Handles a long option; returns true when a prompt flag was just set.
pub(super) fn long(
    args: &mut CliArgs,
    prompt: &mut PromptInput,
    dry_run: &mut bool,
    option: Long<'_>,
    raw: &[String],
    i: &mut usize,
) -> Result<bool, String> {
    let Long { token, name, inline } = option;
    let value = |i: &mut usize, needs: &str| take_value(token, inline, raw, i, needs);
    match name {
        "print" | "headless" => {
            set_print_flag(args, prompt, token, inline)?;
            return Ok(true);
        }
        "json" => {
            if matches!(args.action, CliAction::Usage) {
                if inline.is_some() {
                    return Err(format!("`{token}` does not take a value"));
                }
                once(args.usage_json, token)?;
                args.usage_json = true;
                return Ok(false);
            }
            set_json_flag(args, token, inline)?;
            return Ok(true);
        }
        "prompt" => {
            let text = value(i, "a prompt string")?;
            set_prompt_text(args, prompt, token, text)?;
            return Ok(false);
        }
        "cwd" => {
            once(args.cwd.is_some(), token)?;
            args.cwd = Some(PathBuf::from(value(i, "a folder")?));
        }
        "continue" => {
            once(args.resume_latest, token)?;
            args.resume_latest = true;
        }
        "yes" => set_flag(&mut args.yes, token, inline)?,
        "auto-approve" | "yolo" => set_flag(&mut args.auto_approve, token, inline)?,
        "no-agents-md" => set_flag(&mut args.no_agents_md, token, inline)?,
        "no-mouse" => set_flag(&mut args.no_mouse, token, inline)?,
        "no-session" => set_flag(&mut args.no_session, token, inline)?,
        "no-browser" => match &mut args.action {
            CliAction::Mcp(McpAction::Login { browser, .. }) if inline.is_none() => *browser = Browser::Print,
            _ => return Err("`--no-browser` is only valid with mcp login, and takes no value".to_owned()),
        },
        "dry-run" => set_flag(dry_run, token, inline)?,
        "days" => {
            once(args.usage_days.is_some(), token)?;
            let found = value(i, "a number of days")?;
            let days = found
                .parse::<u32>()
                .map_err(|_| format!("`--days` needs a whole number of days, not `{found}`"))?;
            args.usage_days = Some(days);
        }
        "model" => {
            once(args.model.is_some(), token)?;
            args.model = Some(model_value(value(i, "provider/model")?)?);
        }
        "base-url" => {
            once(args.base_url.is_some(), token)?;
            args.base_url = Some(value(i, "an address")?);
        }
        "key-env" => {
            once(args.key_env.is_some(), token)?;
            let name = value(i, "a variable name")?;
            if !valid_variable(&name) {
                return Err("--key-env needs the name of an environment variable, such as ACME_API_KEY".to_owned());
            }
            args.key_env = Some(name);
        }
        "api-key" => {
            return Err(
                "--api-key is refused: command-line arguments are visible to other programs; use --key-env <NAME> and put the key in that variable"
                    .to_owned(),
            );
        }
        "mode" => {
            once(args.mode.is_some(), token)?;
            args.mode = Some(parse_mode(&value(i, "plan, ask, build, auto or bypass")?)?);
        }
        "effort" => {
            once(args.effort.is_some(), token)?;
            let names = Effort::ALL.map(Effort::name).join(", ");
            let found = value(i, &names)?;
            let effort =
                Effort::from_name(&found).ok_or_else(|| format!("unknown effort `{found}`; use one of {names}"))?;
            args.effort = Some(effort);
        }
        "look" => {
            once(args.look.is_some(), token)?;
            args.look = Some(parse_look(&value(i, "void, paper, mono, or term16")?)?);
        }
        "motion" => {
            once(args.motion.is_some(), token)?;
            args.motion = Some(parse_motion(&value(i, "full, calm, or off")?)?);
        }
        "interactive" => first_message(args, token, value(i, "a message")?)?,
        "resume" => {
            once(args.resume.is_some(), token)?;
            args.resume = Some(value(i, "a session id")?);
        }
        _ => return Err(format!("unknown argument `{token}`; run `ez --help`")),
    }
    Ok(false)
}

fn set_print_flag(
    args: &mut CliArgs,
    prompt: &mut PromptInput,
    token: &str,
    inline: Option<&str>,
) -> Result<(), String> {
    if inline.is_some() {
        return Err(format!("`{token}` does not take a value"));
    }
    once(prompt.printed, token)?;
    prompt.printed = true;
    match &args.action {
        CliAction::Tui => {
            args.action = CliAction::Print(String::new());
            Ok(())
        }
        CliAction::Print(_) => Ok(()),
        CliAction::Json(_) => Err("choose either -p or --json, not both".to_owned()),
        action => Err(format!("cannot combine `{}` with {token}", command_text(action).0)),
    }
}

fn set_json_flag(args: &mut CliArgs, token: &str, inline: Option<&str>) -> Result<(), String> {
    if inline.is_some() {
        return Err(format!("`{token}` does not take a value"));
    }
    match &args.action {
        CliAction::Tui => {
            args.action = CliAction::Json(String::new());
            Ok(())
        }
        CliAction::Json(_) => Err(format!("`{token}` may only be given once")),
        CliAction::Print(_) => Err("choose either -p or --json, not both".to_owned()),
        action => Err(format!("cannot combine `{}` with {token}", command_text(action).0)),
    }
}

fn set_prompt_text(args: &CliArgs, prompt: &mut PromptInput, token: &str, text: String) -> Result<(), String> {
    if !matches!(args.action, CliAction::Tui | CliAction::Print(_) | CliAction::Json(_)) {
        return Err(format!(
            "cannot combine `{}` with {token}",
            command_text(&args.action).0
        ));
    }
    once(prompt.text.is_some() || prompt.stdin, token)?;
    if text == "-" {
        prompt.stdin = true;
    } else {
        prompt.text = Some(text);
    }
    Ok(())
}

/// Takes the message the app opens with.
pub(super) fn first_message(args: &mut CliArgs, token: &str, text: String) -> Result<(), String> {
    once(args.message.is_some(), token)?;
    if text.trim().is_empty() {
        return Err(format!("`{token}` needs a message"));
    }
    args.message = Some(text);
    Ok(())
}
