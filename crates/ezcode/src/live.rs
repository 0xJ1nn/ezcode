//! What stands behind the window: the server's sessions, models and settings, and what you do with them.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use rune::TextEdit;

use ez_protocol::{Config, Doing, ModelId, ModelList, PermissionMode, SavedSession, SessionAction, UiAction, UiUpdate};

use crate::offers::{levels, model_name, provider_name};
use crate::session::{Choices, Row, Seconds, Standing};
use crate::tale::Tale;
use crate::times::ago;
use crate::words;

mod hear;
mod tell;

/// The way to the sessions.
pub trait Way {
    /// Passes on what you did.
    fn act(&self, action: UiAction);
    /// The next piece of news, if there is one.
    fn next(&self) -> Option<UiUpdate>;
}

/// Everything the server has said that the window does not show at once.
pub struct Live {
    way: Box<dyn Way>,
    /// The sessions this window has opened, except the one that shows.
    pub(crate) tales: HashMap<String, Tale>,
    /// The saved sessions, the last used first.
    saved: Vec<SavedSession>,
    /// Sessions begun here that are not saved yet.
    begun: Vec<SavedSession>,
    doing: Vec<Doing>,
    /// Sessions that finished something nobody has looked at.
    unseen: HashSet<String>,
    pub(crate) models: ModelList,
    /// Why there is no list of models, once that is known.
    pub(crate) unlisted: Option<String>,
    pub(crate) usable: Vec<String>,
    pub(crate) config: Config,
    /// Whether the server has said anything about itself.
    pub(crate) connected: bool,
    /// What is typed for a new session, while another one shows.
    draft: String,
    /// The mode chosen for a new session.
    mode: Option<PermissionMode>,
}

impl std::fmt::Debug for Live {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Live")
            .field("saved", &self.saved.len())
            .finish_non_exhaustive()
    }
}

impl Live {
    /// Nothing is known yet; the server says it all in its first messages.
    pub fn new(way: Box<dyn Way>) -> Self {
        Self {
            way,
            tales: HashMap::new(),
            saved: Vec::new(),
            begun: Vec::new(),
            doing: Vec::new(),
            unseen: HashSet::new(),
            models: ModelList::default(),
            unlisted: None,
            usable: Vec::new(),
            config: Config::default(),
            connected: false,
            draft: String::new(),
            mode: None,
        }
    }

    pub(crate) fn tell(&self, id: &str, action: SessionAction) {
        self.way.act(UiAction::Session(id.to_owned(), action));
    }

    pub(crate) fn found(&self, id: &str) -> Option<&SavedSession> {
        self.begun.iter().chain(&self.saved).find(|one| one.id == id)
    }

    fn is_at_work(&self, id: &str) -> bool {
        self.doing.iter().any(|one| one.id == id && one.at_work)
    }

    /// Takes in what all sessions do. One that has just finished is something to look at.
    fn follow(&mut self, now: Vec<Doing>, shown: Option<&str>) {
        for before in self.doing.iter().filter(|one| one.at_work) {
            let goes_on = now.iter().any(|one| one.id == before.id && one.at_work);
            if !goes_on && shown != Some(&before.id) {
                self.unseen.insert(before.id.clone());
            }
        }
        self.doing = now;
    }

    fn rows(&self, shown: Option<&str>, tale: &Tale, now: Seconds) -> Vec<Row> {
        let row = |one: &SavedSession| {
            let doing = self.doing.iter().find(|doing| doing.id == one.id);
            let standing = match doing {
                Some(doing) if doing.asks => Standing::NeedsYou,
                Some(doing) if doing.at_work => Standing::Working,
                _ if self.unseen.contains(&one.id) => Standing::Ready,
                _ => Standing::Done,
            };
            let its = if shown == Some(&one.id) {
                Some(tale)
            } else {
                self.tales.get(&one.id)
            };
            let asks = its.and_then(|tale| tale.ask.as_ref());
            Row {
                id: one.id.clone(),
                title: one.title.clone(),
                project: words::folder(one.folder.as_ref()),
                waits: (standing == Standing::NeedsYou)
                    .then(|| asks.map_or_else(|| "Waits for your answer".to_owned(), |ask| ask.title.clone())),
                ago: ago(now - one.active_at as Seconds),
                standing,
            }
        };
        self.begun.iter().chain(&self.saved).map(row).collect()
    }

    fn projects(&self) -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = Vec::new();
        for one in self.begun.iter().chain(&self.saved) {
            let folder = PathBuf::from(&one.folder);
            if !all.contains(&folder) {
                all.push(folder);
            }
        }
        all
    }

    /// The model of a session, or the one new sessions start with.
    fn model(&self, shown: Option<&str>, tale: &Tale) -> ModelId {
        let saved = shown.and_then(|id| self.found(id));
        let saved = saved
            .and_then(|one| one.model.split_once('/'))
            .map(|(provider, id)| ModelId {
                provider: provider.to_owned(),
                id: id.to_owned(),
            });
        tale.model.clone().or(saved).unwrap_or_else(|| ModelId {
            provider: self.config.provider.clone(),
            id: self.config.model.clone(),
        })
    }

    /// How many tokens the model of a session can hold: as you set it, or as the list of models says.
    fn room(&self, shown: Option<&str>, tale: &Tale) -> Option<u64> {
        let model = self.model(shown, tale);
        let yours = self.config.providers.get(&model.provider);
        let yours = yours.and_then(|provider| provider.models.get(&model.id)?.context_window);
        let listed = || self.models.closest(&model).map(|entry| entry.context_window);
        yours.or_else(listed).filter(|room| *room > 0)
    }

    fn choices(&self, shown: Option<&str>, tale: &Tale) -> Choices {
        let model = self.model(shown, tale);
        let mode = if shown.is_some() { tale.mode } else { self.mode };
        let known = self.models.closest(&model);
        Choices {
            mode: mode.unwrap_or(self.config.permissions.mode),
            crew: None,
            model: model_name(&self.models, &model),
            provider: provider_name(&self.models, &model.provider),
            effort: self.config.effort,
            levels: known.map(|entry| levels(&entry.thinks)).unwrap_or_default(),
        }
    }
}

fn typed(words: &str) -> TextEdit {
    let mut edit = TextEdit::default();
    edit.insert(words);
    edit
}

/// The time of day, in seconds since 1970.
pub fn clock() -> Seconds {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs() as Seconds)
}

#[cfg(test)]
mod tests;
