//! The command-line grammar: tokens, options, subcommands and prompt input.

use std::io::{IsTerminal, Read};

use ez_core::valid_variable;
use ez_models::Effort;

use super::values::{parse_layout, parse_look, parse_mode, parse_motion};
use super::{CliAction, CliArgs, ServerAction, help_text};
use crate::output::{HELP_DOCTOR, HELP_IMPORT, HELP_SCHEMA, HELP_SERVER, HELP_SETUP, HELP_UPDATE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputMode {
    Print,
    Json,
}

impl OutputMode {
    fn missing_prompt(self) -> String {
        match self {
            Self::Print => "-p needs a prompt string (or text on standard input)".to_owned(),
            Self::Json => "--json needs a prompt (or text on standard input)".to_owned(),
        }
    }
}

fn parse_command(token: &str) -> Option<CliAction> {
    Some(match token {
        "doctor" => CliAction::Doctor,
        "update" => CliAction::Update,
        "setup" => CliAction::Setup,
        "import" => CliAction::Import { dry_run: false },
        "server" => CliAction::Server(ServerAction::Status),
        "schema" => CliAction::Schema,
        _ => return None,
    })
}

fn command_text(action: &CliAction) -> (&'static str, &'static str) {
    match action {
        CliAction::Doctor => ("doctor", HELP_DOCTOR),
        CliAction::Setup => ("setup", HELP_SETUP),
        CliAction::Import { .. } => ("import", HELP_IMPORT),
        CliAction::Update => ("update", HELP_UPDATE),
        CliAction::Server(_) => ("server", HELP_SERVER),
        CliAction::Schema => ("schema", HELP_SCHEMA),
        CliAction::Tui | CliAction::Version | CliAction::Help(_) | CliAction::Print(_) | CliAction::Json(_) => {
            ("", help_text())
        }
    }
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
    let mut words = Vec::new();
    let mut i = 0usize;
    let mut after = false;
    let mut just_prompt = false;
    let mut dry_run = false;
    while i < raw.len() {
        let token = raw[i].as_str();
        let prompt_flag = just_prompt;
        just_prompt = false;
        if after {
            words.push(token.to_owned());
        } else if token == "--" {
            after = true;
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
            just_prompt = long(&mut args, token, name, inline, raw, &mut i, &mut dry_run)?;
        } else {
            match token {
                "-h" => {
                    args.action = CliAction::Help(command_text(&args.action).1);
                    return Ok(args);
                }
                "-V" => {
                    args.action = CliAction::Version;
                    return Ok(args);
                }
                "-p" => {
                    set_output(&mut args, OutputMode::Print, token, None)?;
                    just_prompt = true;
                }
                "-y" => args.yes = true,
                "-m" => {
                    once(args.model.is_some(), token)?;
                    let value = take_value(token, None, raw, &mut i, "provider/model")?;
                    args.model = Some(model_value(value)?);
                }
                "-r" => {
                    once(args.resume.is_some(), token)?;
                    args.resume = Some(take_value(token, None, raw, &mut i, "a session id")?);
                }
                _ if token.starts_with('-') && token.len() > 1 && prompt_flag => words.push(token.to_owned()),
                _ if token.starts_with('-') && token.len() > 1 => {
                    return Err(format!("unknown argument `{token}`; run `ez --help`"));
                }
                _ => word(&mut args, token, &mut words)?,
            }
        }
        i += 1;
    }
    validate(&args, &words, dry_run)?;
    args.action = match args.action {
        CliAction::Print(_) => CliAction::Print(prompt_for(OutputMode::Print, &words)?),
        CliAction::Json(_) => CliAction::Json(prompt_for(OutputMode::Json, &words)?),
        CliAction::Import { .. } => CliAction::Import { dry_run },
        action => action,
    };
    Ok(args)
}

/// Handles a long option; returns true when a prompt flag was just set.
fn long(
    args: &mut CliArgs,
    token: &str,
    name: &str,
    inline: Option<&str>,
    raw: &[String],
    i: &mut usize,
    dry_run: &mut bool,
) -> Result<bool, String> {
    let value = |i: &mut usize, needs: &str| take_value(token, inline, raw, i, needs);
    match name {
        "print" | "json" => {
            let mode = if name == "print" {
                OutputMode::Print
            } else {
                OutputMode::Json
            };
            set_output(args, mode, token, inline)?;
            return Ok(true);
        }
        "yes" => set_flag(&mut args.yes, token, inline)?,
        "no-mouse" => set_flag(&mut args.no_mouse, token, inline)?,
        "no-session" => set_flag(&mut args.no_session, token, inline)?,
        "dry-run" => set_flag(dry_run, token, inline)?,
        "model" => {
            once(args.model.is_some(), token)?;
            let value = value(i, "provider/model")?;
            args.model = Some(model_value(value)?);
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
            args.mode = Some(parse_mode(&value(i, "ask, build, auto or bypass")?)?);
        }
        "effort" => {
            once(args.effort.is_some(), token)?;
            let names = Effort::ALL.map(Effort::name).join(", ");
            let found = value(i, &names)?;
            let effort =
                Effort::from_name(&found).ok_or_else(|| format!("unknown effort `{found}`; use one of {names}"))?;
            args.effort = Some(effort);
        }
        "layout" => {
            once(args.layout.is_some(), token)?;
            args.layout = Some(parse_layout(&value(i, "auto, compact, or wide")?)?);
        }
        "look" => {
            once(args.look.is_some(), token)?;
            args.look = Some(parse_look(&value(i, "void, paper, mono, or term16")?)?);
        }
        "motion" => {
            once(args.motion.is_some(), token)?;
            args.motion = Some(parse_motion(&value(i, "full, calm, or off")?)?);
        }
        "resume" => {
            once(args.resume.is_some(), token)?;
            args.resume = Some(value(i, "a session id")?);
        }
        _ => return Err(format!("unknown argument `{token}`; run `ez --help`")),
    }
    Ok(false)
}

fn validate(args: &CliArgs, words: &[String], dry_run: bool) -> Result<(), String> {
    let output = matches!(args.action, CliAction::Print(_) | CliAction::Json(_));
    if args.no_session && !output {
        return Err("`--no-session` is only valid with -p or --json".to_owned());
    }
    if dry_run && !matches!(args.action, CliAction::Import { .. }) {
        return Err("`--dry-run` is only valid with import".to_owned());
    }
    let Some(word) = words.first() else {
        return Ok(());
    };
    if output {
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

fn set_flag(value: &mut bool, token: &str, inline: Option<&str>) -> Result<(), String> {
    if inline.is_some() {
        return Err(format!("`{token}` does not take a value"));
    }
    *value = true;
    Ok(())
}

fn set_output(args: &mut CliArgs, mode: OutputMode, token: &str, inline: Option<&str>) -> Result<(), String> {
    if inline.is_some() {
        return Err(format!("`{token}` does not take a value"));
    }
    match &args.action {
        CliAction::Tui => {
            args.action = match mode {
                OutputMode::Print => CliAction::Print(String::new()),
                OutputMode::Json => CliAction::Json(String::new()),
            };
            Ok(())
        }
        CliAction::Print(_) if mode == OutputMode::Print => Err(format!("`{token}` may only be given once")),
        CliAction::Json(_) if mode == OutputMode::Json => Err(format!("`{token}` may only be given once")),
        CliAction::Print(_) | CliAction::Json(_) => Err("choose either -p or --json, not both".to_owned()),
        action => Err(format!("cannot combine `{}` with {token}", command_text(action).0)),
    }
}

fn once(taken: bool, token: &str) -> Result<(), String> {
    if taken {
        Err(format!("`{token}` may only be given once"))
    } else {
        Ok(())
    }
}

fn model_value(value: String) -> Result<String, String> {
    if value.split('/').any(str::is_empty) {
        return Err("`--model` needs provider/id with both parts, or a bare id".to_owned());
    }
    Ok(value)
}

fn take_value(flag: &str, inline: Option<&str>, raw: &[String], i: &mut usize, needs: &str) -> Result<String, String> {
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

fn word(args: &mut CliArgs, token: &str, words: &mut Vec<String>) -> Result<(), String> {
    if matches!(args.action, CliAction::Print(_) | CliAction::Json(_)) {
        words.push(token.to_owned());
        return Ok(());
    }
    if let Some(command) = parse_command(token) {
        return match &args.action {
            CliAction::Tui => {
                args.action = command;
                Ok(())
            }
            CliAction::Print(_) | CliAction::Json(_) => {
                let flag = if matches!(args.action, CliAction::Print(_)) {
                    "-p/--print"
                } else {
                    "--json"
                };
                Err(format!("cannot combine `{token}` with {flag}"))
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
            CliAction::Print(_) | CliAction::Json(_) => {
                words.push(token.to_owned());
                Ok(())
            }
            action => Err(format!(
                "unexpected argument `{token}`; run `ez {} --help`",
                command_text(action).0
            )),
        };
    }
    match &args.action {
        CliAction::Tui | CliAction::Print(_) | CliAction::Json(_) => {
            words.push(token.to_owned());
            Ok(())
        }
        action => Err(format!(
            "unexpected argument `{token}`; run `ez {} --help`",
            command_text(action).0
        )),
    }
}

fn prompt_for(mode: OutputMode, words: &[String]) -> Result<String, String> {
    if !words.is_empty() {
        let prompt = words.join(" ");
        return if prompt.trim().is_empty() {
            Err(mode.missing_prompt())
        } else {
            Ok(prompt)
        };
    }
    if std::io::stdin().is_terminal() {
        return Err(mode.missing_prompt());
    }
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| format!("cannot read the prompt from standard input: {error}"))?;
    stdin_prompt(mode, &input)
}

fn stdin_prompt(mode: OutputMode, input: &str) -> Result<String, String> {
    let prompt = input.trim_end_matches(['\r', '\n']);
    if prompt.is_empty() {
        Err(mode.missing_prompt())
    } else {
        Ok(prompt.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{OutputMode, stdin_prompt};

    #[test]
    fn stdin_trims_only_trailing_line_ends() {
        assert_eq!(stdin_prompt(OutputMode::Print, "a\nb\r\n"), Ok("a\nb".to_owned()));
        assert_eq!(stdin_prompt(OutputMode::Json, " hi \n"), Ok(" hi ".to_owned()));
        assert!(stdin_prompt(OutputMode::Print, "\r\n").is_err());
    }
}
