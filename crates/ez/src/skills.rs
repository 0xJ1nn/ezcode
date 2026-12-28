//! `ez skills`: lists the user's skills, and installs, updates and removes those from repositories.

use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::Path;

use anyhow::{anyhow, bail};
use ez_protocol::home::home;
use ez_skills::{Address, Checkout, Installed, Skill, files_of, find_all};
use ez_tui::kit::tilde;

use crate::args::SkillsAction;
use crate::output::{agrees, say};

/// Does what the user wants with skills. With `yes`, nothing is asked.
pub(crate) fn skills(cwd: &Path, wanted: SkillsAction, yes: bool) -> anyhow::Result<()> {
    let config = ez_core::user_config_path().ok_or_else(|| anyhow!("there is no home folder to keep skills in"))?;
    let config = config.parent().unwrap_or(&config);
    let installed = Installed::new(config);
    match wanted {
        SkillsAction::List => list(&installed, &find_all(cwd, home().as_deref(), Some(config))),
        SkillsAction::Add(words) => {
            let mut words = words.into_iter();
            let address = Address::read(&words.next().unwrap_or_default())?;
            add(&installed, address, &words.collect::<Vec<_>>(), yes)
        }
        SkillsAction::Update(names) => update(&installed, names, yes),
        SkillsAction::Remove(names) => remove(&installed, &names, yes),
    }
}

fn list(installed: &Installed, all: &[Skill]) -> anyhow::Result<()> {
    if all.is_empty() {
        return say("No skills. `ez skills add owner/repo` shows those of a repository.");
    }
    let origins = installed.all()?;
    for skill in all {
        let path = skill.command.as_ref().unwrap_or(&skill.folder);
        say(&format!("{}  {}", skill.name, tilde(&path.display().to_string())))?;
        // A skill of the project can have the name of an installed one.
        let Some(origin) = origins.get(&skill.name).filter(|_| installed.holds(skill)) else {
            continue;
        };
        let changed = if installed.is_changed(&skill.name)? {
            ", changed by you since"
        } else {
            ""
        };
        say(&format!(
            "    from {} at {}{changed}",
            origin.address,
            short(&origin.commit)
        ))?;
    }
    Ok(())
}

fn add(installed: &Installed, address: Address, names: &[String], yes: bool) -> anyhow::Result<()> {
    let checkout = Checkout::fetch(address)?;
    let found = checkout.skills();
    let from = format!("{} at {}", checkout.address, short(&checkout.commit));
    if found.is_empty() {
        bail!("there is no skill in {from}");
    }
    if names.is_empty() && found.len() > 1 {
        say(&format!("Skills in {from}:"))?;
        for skill in &found {
            say(&format!("\n  {}\n    {}", skill.name, skill.description))?;
        }
        return say(&format!(
            "\nName those you want: ez skills add {} <name…>",
            checkout.address
        ));
    }
    let mut chosen = Vec::new();
    for skill in &found {
        if names.is_empty() || names.contains(&skill.name) {
            installed.check(skill)?;
            chosen.push(skill);
        }
    }
    if let Some(missing) = names
        .iter()
        .find(|name| !found.iter().any(|skill| skill.name == **name))
    {
        bail!("there is no skill {missing} in {from}");
    }
    say(&format!("From {from}:"))?;
    for skill in &chosen {
        say(&format!("\n  {}\n    {}", skill.name, skill.description))?;
        for file in files_of(&skill.folder)? {
            say(&format!("      {file}"))?;
        }
    }
    say(&format!(
        "\nA model follows what a skill says and may run its files, under your permissions.\nUntil you answer, you can read the files in {}",
        checkout.folder().display()
    ))?;
    if !consent(yes, "Install?")? {
        return say("Nothing was installed.");
    }
    for skill in &chosen {
        installed.put(&checkout, skill)?;
        say(&format!(
            "{} is installed. New sessions can use it, also as /{0}.",
            skill.name
        ))?;
    }
    Ok(())
}

fn update(installed: &Installed, names: Vec<String>, yes: bool) -> anyhow::Result<()> {
    let names = if names.is_empty() {
        installed.all()?.into_keys().collect()
    } else {
        names
    };
    if names.is_empty() {
        return say("No skill was installed with `ez skills add`.");
    }
    let mut fetched: BTreeMap<Address, Checkout> = BTreeMap::new();
    for name in names {
        let origin = installed.origin(&name)?;
        if !fetched.contains_key(&origin.address) {
            let checkout = Checkout::fetch(origin.address.clone())?;
            fetched.insert(origin.address.clone(), checkout);
        }
        let Some(checkout) = fetched.get(&origin.address) else {
            continue;
        };
        let Some(new) = checkout.skills().into_iter().find(|skill| skill.name == name) else {
            say(&format!(
                "{name} is no longer in {}. Yours stays as it is.",
                origin.address
            ))?;
            continue;
        };
        let difference = installed.difference(&new)?;
        if difference.is_empty() {
            say(&format!("{name} is up to date."))?;
            if origin.commit != checkout.commit {
                // Remembers the newer commit with the same files.
                installed.put(checkout, &new)?;
            }
            continue;
        }
        let commits = format!("from {} to {}", short(&origin.commit), short(&checkout.commit));
        say(&format!("{name}, {commits}:\n\n{difference}"))?;
        if installed.is_changed(&name)? {
            say("You changed this skill since it was installed. The update replaces your change.")?;
        }
        if consent(yes, &format!("Update {name}?"))? {
            installed.put(checkout, &new)?;
            say(&format!("{name} is updated. New sessions use it."))?;
        } else {
            say(&format!("{name} stays as it is."))?;
        }
    }
    Ok(())
}

fn remove(installed: &Installed, names: &[String], yes: bool) -> anyhow::Result<()> {
    for name in names {
        let origin = installed.origin(name)?;
        let changed = if installed.is_changed(name)? {
            " You changed it since, and your change goes too."
        } else {
            ""
        };
        say(&format!("{name} is from {}.{changed}", origin.address))?;
        if consent(yes, &format!("Delete {name}?"))? {
            installed.remove(name)?;
            say(&format!("{name} is deleted."))?;
        } else {
            say(&format!("{name} stays."))?;
        }
    }
    Ok(())
}

fn consent(yes: bool, question: &str) -> anyhow::Result<bool> {
    if yes {
        return Ok(true);
    }
    if !std::io::stdin().is_terminal() {
        bail!("nothing was changed; add --yes to go on without a question");
    }
    Ok(agrees(question)?)
}

/// The start of a commit's name, as git shortens it.
fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}
