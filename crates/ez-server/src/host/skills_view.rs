//! The skills of a folder for a window: which there are, and what the user installs, updates and removes.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::visible_text;
use ez_protocol::{FoundSkill, SkillOrigin, SkillRow, SkillsAsk, SkillsNews, SkillsOf, UiUpdate};
use ez_skills::{Address, Checkout, InstallError, Installed, Skill, files_of};

use crate::host::runner::skill_rows;
use crate::host::{Host, WindowId};
use crate::tui_session::skills_for;

const SKILL_FILE: &str = "SKILL.md";

/// The repository a window looked into last. Its files stay as they were shown until another one takes its place.
pub(super) type LastCheckout = Arc<Mutex<Option<Checkout>>>;

impl Host {
    /// Does what a window wants with the skills of a folder.
    pub(super) fn skills(&self, window: WindowId, folder: PathBuf, ask: SkillsAsk) {
        let Some(open) = self.windows.get(&window) else {
            return;
        };
        let (updates, checkout) = (open.updates.clone(), Arc::clone(&open.checkout));
        let is_own_folder = folder == open.start.cwd;
        tokio::task::spawn_blocking(move || {
            let changes = matches!(ask, SkillsAsk::Add(_) | SkillsAsk::Update(_) | SkillsAsk::Remove(_));
            let news = answer(&folder, ask, &checkout).unwrap_or_else(SkillsNews::Failed);
            if changes && is_own_folder {
                let _ = updates.send(UiUpdate::Skills(None, skill_rows(&skills_for(&folder))));
            }
            let _ = updates.send(UiUpdate::SkillsOf(folder, news));
        });
    }
}

fn answer(folder: &Path, ask: SkillsAsk, checkout: &LastCheckout) -> Result<SkillsNews, String> {
    let config = ez_core::user_config_path().ok_or("there is no home folder to keep skills in")?;
    let installed = Installed::new(config.parent().unwrap_or(&config));
    let last = || checkout.lock().unwrap_or_else(PoisonError::into_inner);
    match ask {
        SkillsAsk::List => list(folder, &installed),
        SkillsAsk::Fetch(address) => {
            let fetched = Address::read(&address).and_then(Checkout::fetch).map_err(in_words)?;
            let news = found(&fetched, &installed)?;
            *last() = Some(fetched);
            Ok(news)
        }
        SkillsAsk::Read { of, name, file } => {
            let skills = match of {
                SkillsOf::Folder => skills_for(folder),
                SkillsOf::Repository => last().as_ref().map(Checkout::skills).unwrap_or_default(),
            };
            read(&named(&skills, &name)?, file)
        }
        SkillsAsk::Add(names) => {
            let last = last();
            let from = last.as_ref().ok_or("look into the repository first")?;
            let skills = from.skills();
            let chosen: Vec<Skill> = names
                .iter()
                .map(|name| named(&skills, name))
                .collect::<Result<_, _>>()?;
            // All of them can go in before the first one does.
            chosen
                .iter()
                .try_for_each(|skill| installed.check(skill))
                .map_err(in_words)?;
            chosen
                .iter()
                .try_for_each(|skill| installed.put(from, skill))
                .map_err(in_words)?;
            list(folder, &installed)
        }
        SkillsAsk::Compare(name) => {
            let fetched = Checkout::fetch(installed.origin(&name).map_err(in_words)?.address).map_err(in_words)?;
            let news = compare(name, &fetched, &installed)?;
            *last() = Some(fetched);
            Ok(news)
        }
        SkillsAsk::Update(name) => {
            let last = last();
            let origin = installed.origin(&name).map_err(in_words)?;
            let from = last.as_ref().filter(|from| from.address == origin.address);
            let from = from.ok_or("look at what the update changes first")?;
            installed.put(from, &named(&from.skills(), &name)?).map_err(in_words)?;
            list(folder, &installed)
        }
        SkillsAsk::Remove(name) => {
            installed.remove(&name).map_err(in_words)?;
            list(folder, &installed)
        }
    }
}

fn list(folder: &Path, installed: &Installed) -> Result<SkillsNews, String> {
    let origins = installed.all().map_err(in_words)?;
    let mut rows = Vec::new();
    for skill in skills_for(folder) {
        // A skill of the project can have the name of an installed one.
        let origin = match origins.get(&skill.name).filter(|_| installed.holds(&skill)) {
            Some(origin) => Some(SkillOrigin {
                address: origin.address.to_string(),
                commit: origin.commit.clone(),
                is_changed: installed.is_changed(&skill.name).map_err(in_words)?,
            }),
            None => None,
        };
        rows.push(SkillRow {
            origin,
            path: skill.command.unwrap_or(skill.folder),
            description: skill.description,
            name: skill.name,
        });
    }
    Ok(SkillsNews::List(rows))
}

fn found(checkout: &Checkout, installed: &Installed) -> Result<SkillsNews, String> {
    let row = |skill: Skill| {
        Ok(FoundSkill {
            files: files_of(&skill.folder).map_err(in_words)?,
            refused: installed.check(&skill).err().map(in_words),
            description: skill.description,
            name: skill.name,
        })
    };
    Ok(SkillsNews::Found {
        address: checkout.address.to_string(),
        commit: checkout.commit.clone(),
        skills: checkout.skills().into_iter().map(row).collect::<Result<_, String>>()?,
    })
}

fn read(skill: &Skill, file: Option<String>) -> Result<SkillsNews, String> {
    let (folder, files) = match &skill.command {
        Some(path) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            (path.parent().unwrap_or(path), vec![name])
        }
        None => (skill.folder.as_path(), files_of(&skill.folder).map_err(in_words)?),
    };
    let main = files.iter().find(|file| *file == SKILL_FILE).or(files.first());
    let file = file.or_else(|| main.cloned()).unwrap_or_default();
    if !files.contains(&file) {
        return Err(format!("{} has no file {file}", skill.name));
    }
    let bytes = std::fs::read(folder.join(&file)).map_err(|error| format!("{file}: {error}"))?;
    Ok(SkillsNews::Text {
        name: skill.name.clone(),
        files,
        file,
        text: visible_text(&String::from_utf8_lossy(&bytes)),
    })
}

fn compare(name: String, checkout: &Checkout, installed: &Installed) -> Result<SkillsNews, String> {
    let origin = installed.origin(&name).map_err(in_words)?;
    let skills = checkout.skills();
    let new = skills.iter().find(|skill| skill.name == name);
    let new = new.ok_or_else(|| format!("{name} is no longer in {}. Yours stays as it is.", origin.address))?;
    Ok(SkillsNews::Difference {
        text: installed.difference(new).map_err(in_words)?,
        is_changed: installed.is_changed(&name).map_err(in_words)?,
        from: origin.commit,
        to: checkout.commit.clone(),
        name,
    })
}

fn named(skills: &[Skill], name: &str) -> Result<Skill, String> {
    let skill = skills.iter().find(|skill| skill.name == name);
    skill.cloned().ok_or_else(|| format!("there is no skill {name}"))
}

fn in_words(error: InstallError) -> String {
    error.to_string()
}
