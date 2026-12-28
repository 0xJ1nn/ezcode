//! `ez hooks`: lists the hooks of this folder, and takes the user's yes to those a project brings.

use std::io::IsTerminal;
use std::path::Path;

use anyhow::{anyhow, bail};
use ez_protocol::{HookGroup, Hooks};
use ez_server::hooks::{HooksOfProject, allow_hooks, forget_hooks, hooks_of_project, in_words};

use crate::args::HooksAction;
use crate::output::{agrees, say};

/// Does what the user wants with the hooks of `cwd`. With `yes`, nothing is asked.
pub(crate) fn hooks(cwd: &Path, wanted: HooksAction, yes: bool) -> anyhow::Result<()> {
    let project = hooks_of_project(cwd).map_err(|why| anyhow!(why));
    match wanted {
        HooksAction::List => list(cwd, project?),
        HooksAction::Allow => allow(project?, yes),
        HooksAction::Forget => {
            let folder = project.ok().flatten().map(|found| found.set.folder);
            if forget_hooks(folder.as_deref().unwrap_or(cwd)).map_err(|why| anyhow!(why))? {
                say("Your yes to the hooks of this project is taken back.")
            } else {
                say("You have not said yes to hooks of this project.")
            }
        }
    }
}

fn list(cwd: &Path, project: Option<HooksOfProject>) -> anyhow::Result<()> {
    let own = ez_core::load_config(ez_core::user_config_path().as_deref(), cwd)?
        .config
        .hooks;
    if own.is_empty() && project.is_none() {
        return say("No hooks. Name some under hooks in your config, or in the .ez/config.jsonc of a project.");
    }
    if !own.is_empty() {
        say("From your config:")?;
        show(&own)?;
    }
    if let Some(HooksOfProject { set, status }) = project {
        say(&format!("From this project ({}):", in_words(&status)))?;
        show(&set.hooks)?;
    }
    Ok(())
}

fn allow(project: Option<HooksOfProject>, yes: bool) -> anyhow::Result<()> {
    let Some(HooksOfProject { set, .. }) = project else {
        return say("This project brings no hooks. Your own need no yes.");
    };
    if !yes && !std::io::stdin().is_terminal() {
        bail!("nothing was allowed; add --yes to allow without a question");
    }
    say("This project wants to run, as you and outside the sandbox:")?;
    show(&set.hooks)?;
    if !yes && !agrees("Allow these hooks?")? {
        return say("Nothing was allowed.");
    }
    allow_hooks(&set).map_err(|why| anyhow!(why))?;
    say("The hooks of this project are allowed until they change.")
}

fn show(hooks: &Hooks) -> anyhow::Result<()> {
    let moments: [(&str, &[HookGroup]); 4] = [
        ("SessionStart", &hooks.session_start),
        ("PreToolUse", &hooks.pre_tool_use),
        ("PostToolUse", &hooks.post_tool_use),
        ("Stop", &hooks.stop),
    ];
    for (moment, groups) in moments {
        for group in groups {
            for hook in &group.hooks {
                let on = if group.matcher.is_empty() {
                    String::new()
                } else {
                    format!(" {}", group.matcher)
                };
                let arguments: Vec<String> = hook.args.iter().flatten().map(|word| format!(" {word:?}")).collect();
                let command = format!("{}{}", hook.command, arguments.concat()).replace('\n', "\n    ");
                say(&format!("  {moment}{on}\n    {command}"))?;
            }
        }
    }
    Ok(())
}
