//! The command-line grammar: tokens, options, subcommands and prompt input.

use std::path::PathBuf;

pub(super) use super::login::command_text;
use super::login::parse_standalone;
use super::options::{Long, first_message, long, mcp_word, skills_word};
use super::prompt::{OutputMode, PromptInput};
use super::values::{model_value, once};
use super::{AuthAction, CliAction, CliArgs, HooksAction, McpAction, ServerAction, SkillsAction};
use crate::mcp_sign_in::Browser;

#[derive(Debug, Default)]
pub(super) struct Flags {
    after: bool,
    just_prompt: bool,
    pub(super) dry_run: bool,
    pub(super) no_browser: bool,
}

fn parse_command(token: &str) -> Option<CliAction> {
    Some(match token {
        "doctor" => CliAction::Doctor,
        "update" => CliAction::Update,
        "setup" => CliAction::Setup,
        "import" => CliAction::Import { dry_run: false },
        "server" => CliAction::Server(ServerAction::Status),
        "mcp" => CliAction::Mcp(McpAction::List),
        "hooks" => CliAction::Hooks(HooksAction::List),
        "skills" => CliAction::Skills(SkillsAction::List),
        "schema" => CliAction::Schema,
        "usage" => CliAction::Usage,
        _ => return None,
    })
}

fn parse_server_action(token: &str) -> Option<ServerAction> {
    match token {
        "stop" => Some(ServerAction::Stop),
        "run" => Some(ServerAction::Run),
        _ => None,
    }
}

/// Parses raw arguments (excluding `argv[0]`) and reads the prompt from stdin when needed.
pub fn parse_args(raw: &[String]) -> Result<CliArgs, String> {
    let mut args = CliArgs::default();
    let mut prompt = PromptInput::default();
    let mut words = Vec::new();
    let mut flags = Flags::default();
    let mut i = 0usize;
    while i < raw.len() {
        let token = raw[i].as_str();
        let prompt_allowed = std::mem::take(&mut flags.just_prompt);
        if flags.after {
            words.push(token.to_owned());
        } else if token == "--" {
            flags.after = true;
        } else if let Some(rest) = token.strip_prefix("--") {
            let (name, inline) = rest.split_once('=').map_or((rest, None), |(n, v)| (n, Some(v)));
            if name == "help" || name == "version" {
                if inline.is_some() {
                    return Err(format!("`{token}` does not take a value"));
                }
                let help = command_text(&args.action).1;
                args.action = if name == "help" {
                    CliAction::Help(help)
                } else {
                    CliAction::Version
                };
                return Ok(args);
            }
            flags.just_prompt = long(
                &mut args,
                &mut prompt,
                &mut flags,
                Long { token, name, inline },
                raw,
                &mut i,
            )?;
        } else if matches!(args.action, CliAction::Tui)
            && !prompt_active(&args, &prompt)
            && words.is_empty()
            && let Some(standalone) = parse_standalone(&raw[i..])
        {
            args.action = standalone?;
            break;
        } else {
            short(
                &mut args,
                &mut prompt,
                &mut flags,
                prompt_allowed,
                token,
                raw,
                &mut i,
                &mut words,
            )?;
            if matches!(args.action, CliAction::Help(_) | CliAction::Version) {
                return Ok(args);
            }
        }
        i += 1;
    }
    validate(&args, &words, &prompt, &flags)?;
    finish(args, prompt, words, &flags)
}

#[allow(clippy::too_many_arguments)]
fn short(
    args: &mut CliArgs,
    prompt: &mut PromptInput,
    flags: &mut Flags,
    prompt_allowed: bool,
    token: &str,
    raw: &[String],
    i: &mut usize,
    words: &mut Vec<String>,
) -> Result<(), String> {
    match token {
        "-h" => args.action = CliAction::Help(command_text(&args.action).1),
        "-V" => args.action = CliAction::Version,
        "-p" => {
            prompt_flag(args, prompt, token)?;
            flags.just_prompt = true;
        }
        "-C" => {
            once(args.cwd.is_some(), token)?;
            args.cwd = Some(PathBuf::from(take_value(token, None, raw, i, "a folder")?));
        }
        "-c" => {
            once(args.resume_latest, token)?;
            args.resume_latest = true;
        }
        "-y" => args.yes = true,
        "-m" => {
            once(args.model.is_some(), token)?;
            args.model = Some(model_value(take_value(token, None, raw, i, "provider/model")?)?);
        }
        "-i" => first_message(args, token, take_value(token, None, raw, i, "a message")?)?,
        "-r" => {
            once(args.resume.is_some(), token)?;
            args.resume = Some(take_value(token, None, raw, i, "a session id")?);
        }
        "-" if prompt_active(args, prompt) => prompt.stdin = true,
        _ if token.starts_with('-') && token.len() > 1 && prompt_allowed => words.push(token.to_owned()),
        _ if token.starts_with('-') && token.len() > 1 => {
            return Err(format!("unknown argument `{token}`; run `ez --help`"));
        }
        _ => word(args, prompt, token, words)?,
    }
    Ok(())
}

fn prompt_active(args: &CliArgs, prompt: &PromptInput) -> bool {
    matches!(args.action, CliAction::Print(_) | CliAction::Json(_))
        || prompt.text.is_some()
        || prompt.stdin
        || prompt.short
}

fn prompt_flag(args: &mut CliArgs, prompt: &mut PromptInput, token: &str) -> Result<(), String> {
    once(prompt.short, token)?;
    prompt.short = true;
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

fn validate(args: &CliArgs, words: &[String], prompt: &PromptInput, flags: &Flags) -> Result<(), String> {
    if matches!(args.action, CliAction::Help(_) | CliAction::Version) {
        return Ok(());
    }
    let output = matches!(args.action, CliAction::Print(_) | CliAction::Json(_));
    let pending_prompt = matches!(args.action, CliAction::Tui) && (prompt.text.is_some() || prompt.stdin);
    let headless = output || pending_prompt;
    if args.message.is_some() && (headless || !matches!(args.action, CliAction::Tui)) {
        return Err("`-i` opens the app, so it cannot be combined with a command, -p or --json".to_owned());
    }
    if args.no_session && !headless {
        return Err("`--no-session` is only valid with -p or --json".to_owned());
    }
    if flags.dry_run && !matches!(args.action, CliAction::Import { .. }) {
        return Err("`--dry-run` is only valid with import".to_owned());
    }
    if flags.no_browser
        && !matches!(
            args.action,
            CliAction::Mcp(McpAction::Login { .. }) | CliAction::Auth(AuthAction::Login { .. })
        )
    {
        return Err("`--no-browser` is only valid with mcp login or login, and takes no value".to_owned());
    }
    if args.usage_days.is_some() && !matches!(args.action, CliAction::Usage) {
        return Err("`--days` is only valid with usage".to_owned());
    }
    if matches!(args.action, CliAction::Usage) && !args.usage_json {
        return Err("`usage` needs --json".to_owned());
    }
    if args.resume.is_some() && args.resume_latest {
        return Err("choose either --resume or --continue".to_owned());
    }
    if !headless && (prompt.text.is_some() || prompt.stdin) {
        return Err(format!(
            "cannot combine `{}` with --prompt",
            command_text(&args.action).0
        ));
    }
    if let CliAction::Mcp(
        McpAction::Allow(name) | McpAction::Forget(name) | McpAction::Login { name, .. } | McpAction::Logout(name),
    ) = &args.action
        && name.is_empty()
    {
        return Err("name the MCP server; `ez mcp` lists them".to_owned());
    }
    match &args.action {
        CliAction::Skills(SkillsAction::Add(words)) if words.is_empty() => {
            return Err("name a repository, such as owner/repo".to_owned());
        }
        CliAction::Skills(SkillsAction::Remove(names)) if names.is_empty() => {
            return Err("name the skill; `ez skills` lists them".to_owned());
        }
        _ => {}
    }
    let Some(word) = words.first() else {
        return Ok(());
    };
    if headless {
        return Ok(());
    }
    if matches!(args.action, CliAction::Tui) {
        if parse_server_action(word).is_some() {
            return Err(format!("`{word}` is only valid after `server`; run `ez server {word}`"));
        }
        return Err(format!("unknown argument `{word}`; run `ez --help`"));
    }
    let name = command_text(&args.action).0;
    Err(format!("unexpected argument `{word}`; run `ez {name} --help`"))
}

fn finish(args: CliArgs, prompt: PromptInput, words: Vec<String>, flags: &Flags) -> Result<CliArgs, String> {
    let mut args = args;
    match &mut args.action {
        CliAction::Print(_) => args.action = CliAction::Print(prompt.resolve(OutputMode::Print, &words)?),
        CliAction::Json(_) => args.action = CliAction::Json(prompt.resolve(OutputMode::Json, &words)?),
        CliAction::Tui if prompt.text.is_some() || prompt.stdin => {
            args.action = CliAction::Print(prompt.resolve(OutputMode::Print, &words)?);
        }
        CliAction::Import { dry_run } => *dry_run = flags.dry_run,
        CliAction::Mcp(McpAction::Login { browser, .. }) | CliAction::Auth(AuthAction::Login { browser, .. })
            if flags.no_browser =>
        {
            *browser = Browser::Print;
        }
        _ => {}
    }
    Ok(args)
}

pub(super) fn set_flag(value: &mut bool, token: &str, inline: Option<&str>) -> Result<(), String> {
    if inline.is_some() {
        return Err(format!("`{token}` does not take a value"));
    }
    *value = true;
    Ok(())
}

pub(super) fn take_value(
    flag: &str,
    inline: Option<&str>,
    raw: &[String],
    i: &mut usize,
    needs: &str,
) -> Result<String, String> {
    let missing = || format!("{flag} needs {needs}");
    let value = match inline {
        Some(value) => value.to_owned(),
        None => {
            let value = raw.get(*i + 1).ok_or_else(missing)?;
            if value.starts_with('-') && value.len() > 1 {
                return Err(missing());
            }
            *i += 1;
            value.clone()
        }
    };
    if value.is_empty() {
        return Err(missing());
    }
    Ok(value)
}

fn word(args: &mut CliArgs, prompt: &PromptInput, token: &str, words: &mut Vec<String>) -> Result<(), String> {
    if matches!(args.action, CliAction::Print(_) | CliAction::Json(_)) || prompt.text.is_some() || prompt.stdin {
        words.push(token.to_owned());
        return Ok(());
    }
    if let CliAction::Mcp(action) = &mut args.action {
        return mcp_word(action, token);
    }
    if let CliAction::Skills(action) = &mut args.action {
        return skills_word(action, token);
    }
    if let CliAction::Hooks(action) = &mut args.action {
        *action = match (*action, token) {
            (HooksAction::List, "allow") => HooksAction::Allow,
            (HooksAction::List, "forget") => HooksAction::Forget,
            _ => return Err("`hooks` takes one of `allow` or `forget`".to_owned()),
        };
        return Ok(());
    }
    if let Some(command) = parse_command(token) {
        return match &args.action {
            CliAction::Tui => {
                args.action = command;
                Ok(())
            }
            action => Err(format!(
                "cannot use two subcommands (`{}` and `{token}`)",
                command_text(action).0
            )),
        };
    }
    if let Some(action) = parse_server_action(token) {
        return match &args.action {
            CliAction::Server(ServerAction::Status) => {
                args.action = CliAction::Server(action);
                Ok(())
            }
            CliAction::Server(_) => Err("`server` takes one of `stop` or `run`".to_owned()),
            CliAction::Tui => Err(format!(
                "`{token}` is only valid after `server`; run `ez server {token}`"
            )),
            action => Err(format!(
                "unexpected argument `{token}`; run `ez {} --help`",
                command_text(action).0
            )),
        };
    }
    match &args.action {
        CliAction::Tui => {
            words.push(token.to_owned());
            Ok(())
        }
        action => Err(format!(
            "unexpected argument `{token}`; run `ez {} --help`",
            command_text(action).0
        )),
    }
}
