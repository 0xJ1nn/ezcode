//! What the server says, taken into the window.

use rune::Tx;

use ez_protocol::{Event, UiUpdate};

use crate::diff::Diff;
use crate::live::{Live, clock, typed};
use crate::menu::Menu;
use crate::offers::offers;
use crate::over::Over;
use crate::session::Standing;
use crate::tale::Tale;
use crate::window::Window;

impl Window {
    /// Takes in everything the server has said since the last time. True when some of it can be seen.
    pub(crate) fn hear(&mut self, tx: &mut Tx) -> bool {
        let (mut any, mut seen) = (false, false);
        while let Some(news) = self.live.as_ref().and_then(|live| live.way.next()) {
            seen |= self.is_in_sight(&news);
            self.take(news, tx);
            any = true;
        }
        if !any {
            return false;
        }
        self.tale.read_answer();
        let before = std::mem::take(&mut self.sessions);
        self.refresh();
        seen || before != self.sessions
    }

    /// Whether a piece of news changes more than the list of sessions. What another session says does not.
    fn is_in_sight(&self, news: &UiUpdate) -> bool {
        let id = match news {
            UiUpdate::Event(event) => event.session_id(),
            UiUpdate::Ask(id, _)
            | UiUpdate::Answered(id)
            | UiUpdate::Queue(id, ..)
            | UiUpdate::Mode(id, _)
            | UiUpdate::Notice(id, _)
            | UiUpdate::CloseTab(id)
            | UiUpdate::Changes(id, _)
            | UiUpdate::ProjectFiles(id, _)
            | UiUpdate::Commits(id, _)
            | UiUpdate::Spend(id, _)
            | UiUpdate::GiveBack(id, _)
            | UiUpdate::Branch(id, _)
            | UiUpdate::RewindPoints(id, _)
            | UiUpdate::Replay { session_id: id, .. } => id,
            UiUpdate::Doing(_) => return false,
            UiUpdate::Left(_)
            | UiUpdate::Skills(..)
            | UiUpdate::NoKey { .. }
            | UiUpdate::Forked(_)
            | UiUpdate::Sessions(_)
            | UiUpdate::Settings(_)
            | UiUpdate::Models(_)
            | UiUpdate::NoModelList(_)
            | UiUpdate::Usable(_)
            | UiUpdate::Mcp(..)
            | UiUpdate::Hooks(..)
            | UiUpdate::SkillsOf(..)
            | UiUpdate::Crew(..)
            | UiUpdate::Looks(..)
            | UiUpdate::Widgets(..)
            | UiUpdate::KeyChecked(..)
            | UiUpdate::KeySaved { .. }
            | UiUpdate::Toast { .. } => return true,
        };
        self.shown.as_deref() == Some(id)
    }

    /// Counts the seconds while the server is there. True when a time on screen is another one now.
    pub(crate) fn count_time(&mut self, tx: &mut Tx) -> bool {
        if self.live.is_none() {
            return false;
        }
        let now = clock();
        let every = if self.sessions.iter().any(|row| row.standing == Standing::Working) {
            1
        } else {
            60
        };
        tx.wake_at_unix((now / every + 1) * every * 1000);
        let passed = now / every != self.seconds / every;
        if passed {
            self.seconds = now;
            self.refresh();
        }
        passed
    }

    /// Works out what the window shows from what the server has said.
    pub(super) fn refresh(&mut self) {
        let Some(live) = &self.live else { return };
        self.sessions = live.rows(self.shown.as_deref(), &self.tale, self.seconds);
        self.choices = live.choices(self.shown.as_deref(), &self.tale);
        self.room = live.room(self.shown.as_deref(), &self.tale);
        let known = live.projects();
        let new = self.projects.iter().filter(|folder| !known.contains(folder)).cloned();
        self.projects = new.chain(known.iter().cloned()).collect();
        if self.project.is_none() {
            self.project = self.projects.first().cloned();
        }
        self.connect.none = self.why_no_models();
        if self.menu == Some(Menu::Model) {
            self.look_up_models();
        }
        if self.over == Some(Over::Providers) {
            self.connect.providers = self.known_providers();
        }
    }

    pub(crate) fn look_up_models(&mut self) {
        if let Some(live) = &self.live {
            let in_use = live.model(self.shown.as_deref(), &self.tale);
            self.offers = offers(&live.models, &live.usable, &in_use);
        }
    }

    fn tale_of(&mut self, id: &str) -> Option<&mut Tale> {
        if self.shown.as_deref() == Some(id) {
            return Some(&mut self.tale);
        }
        Some(self.live.as_mut()?.tales.entry(id.to_owned()).or_default())
    }

    fn with_tale(&mut self, id: &str, change: impl FnOnce(&mut Tale)) {
        if let Some(tale) = self.tale_of(id) {
            change(tale);
        }
    }

    fn take(&mut self, news: UiUpdate, tx: &mut Tx) {
        let now = clock();
        match news {
            UiUpdate::Event(event) => {
                let id = event.session_id().to_owned();
                let changed = matches!(event, Event::FilesChanged { .. }) && self.shown.as_ref() == Some(&id);
                self.with_tale(&id, |tale| tale.apply(event, Some(now)));
                if changed {
                    self.look_up_view();
                }
            }
            UiUpdate::Ask(id, question) => self.with_tale(&id, |tale| tale.asks(question)),
            UiUpdate::Answered(id) => self.with_tale(&id, |tale| tale.ask = None),
            UiUpdate::Changes(id, files) => {
                self.with_tale(&id, |tale| tale.diffs = files.into_iter().map(Diff::from).collect());
            }
            UiUpdate::Spend(id, spend) => self.with_tale(&id, |tale| tale.spend = Some(spend)),
            UiUpdate::Commits(id, commits) => self.with_tale(&id, |tale| tale.commits = Some(commits)),
            UiUpdate::ProjectFiles(id, files) => self.with_tale(&id, |tale| tale.fill_tree(files)),
            UiUpdate::Branch(id, branch) => self.with_tale(&id, |tale| tale.branch = branch),
            UiUpdate::Mode(id, mode) => self.with_tale(&id, |tale| tale.mode = Some(mode)),
            UiUpdate::Notice(id, words) => self.with_tale(&id, |tale| tale.note(words)),
            UiUpdate::GiveBack(id, words) => self.give_back(&id, &words),
            UiUpdate::NoKey {
                session_id, provider, ..
            } => {
                let words = format!("{} has no key yet.", self.name_of(&provider));
                if let Some(live) = &mut self.live {
                    live.usable.retain(|known| *known != provider);
                }
                self.with_tale(&session_id, |tale| tale.needs_key(provider, words));
            }
            UiUpdate::Replay {
                session_id,
                events,
                standing,
            } => {
                let known = self.tale_of(&session_id).is_some_and(|tale| !tale.is_new());
                self.with_tale(&session_id, |tale| tale.replay(events, standing, now));
                if self.shown.as_deref() == Some(session_id.as_str()) {
                    if self.typed.text.is_empty() {
                        self.typed = typed(&self.tale.draft);
                    }
                    if known {
                        // The server is there again, and has not been asked for what the panel shows.
                        self.look_up_view();
                    }
                }
            }
            UiUpdate::Mcp(_, news) => self.hear_mcp(news),
            UiUpdate::Hooks(_, hooks) => self.hear_hooks(*hooks),
            UiUpdate::SkillsOf(_, news) => self.hear_skills(news),
            UiUpdate::Crew(_, news) => self.hear_crew(news, tx),
            UiUpdate::Looks(_, news) => self.hear_looks(news),
            UiUpdate::Widgets(_, news) => self.hear_widgets(news),
            UiUpdate::KeyChecked(number, said) => self.key_checked(number, said),
            UiUpdate::KeySaved { provider, failed } => self.key_saved(&provider, failed, tx),
            UiUpdate::CloseTab(id) => {
                if self.shown.as_deref() == Some(id.as_str()) {
                    self.turn_to(None);
                }
                self.live.iter_mut().for_each(|live| {
                    live.tales.remove(&id);
                });
            }
            UiUpdate::Toast { text, sub, error } => {
                let words = sub.map_or_else(|| text.clone(), |sub| format!("{text}: {sub}"));
                self.say(words, error, tx);
            }
            UiUpdate::Sessions(_)
            | UiUpdate::Doing(_)
            | UiUpdate::Settings(_)
            | UiUpdate::Models(_)
            | UiUpdate::NoModelList(_)
            | UiUpdate::Usable(_) => self.learn(news),
            // Waiting messages stand in the conversation; the others belong to parts this window does not have.
            UiUpdate::Queue(..)
            | UiUpdate::Left(_)
            | UiUpdate::Skills(..)
            | UiUpdate::Forked(_)
            | UiUpdate::RewindPoints(..) => {}
        }
    }

    /// Takes in what is not about one session.
    fn learn(&mut self, news: UiUpdate) {
        let shown = self.shown.clone();
        let Some(live) = &mut self.live else { return };
        if let UiUpdate::Sessions(saved) = news {
            live.begun.retain(|one| !saved.iter().any(|known| known.id == one.id));
            live.saved = saved;
        } else if let UiUpdate::Doing(now) = news {
            let works = |live: &Live| shown.as_deref().is_some_and(|id| live.is_at_work(id));
            let worked = works(live);
            live.follow(now, shown.as_deref());
            if worked && !works(live) {
                // The turn may have ended with a commit.
                self.look_up_view();
            }
        } else if let UiUpdate::Settings(config) = news {
            live.config = *config;
            live.connected = true;
        } else if let UiUpdate::Models(models) = news {
            live.unlisted = None;
            live.models = models;
        } else if let UiUpdate::NoModelList(why) = news {
            let short = why.strip_prefix("catalog request failed: ").unwrap_or(&why);
            live.unlisted = Some(short.to_owned());
        } else if let UiUpdate::Usable(names) = news {
            live.usable = names;
        }
    }

    /// Puts a message that could not be sent back where it was written.
    fn give_back(&mut self, id: &str, words: &str) {
        self.with_tale(id, |tale| tale.give_back(words));
        if self.shown.as_deref() == Some(id) {
            if self.typed.text.is_empty() {
                self.typed = typed(words);
            }
        } else {
            self.with_tale(id, |tale| words.clone_into(&mut tale.draft));
        }
    }
}
