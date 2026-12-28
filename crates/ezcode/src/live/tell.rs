//! What you do in the window, passed on to the server.

use ez_protocol::{
    ApprovalReply, Effort, ErrorCause, PermissionMode, SavedSession, SessionAction, Setting, UiAction, WhileWorking,
    new_session_id,
};

use crate::live::{clock, typed};
use crate::offers::Offer;
use crate::session::Part;
use crate::tale::{LATER, QUEUED, SENT};
use crate::window::Window;

impl Window {
    /// Shows another session, or the start of a new one, and puts this one away with what is typed for it.
    pub(crate) fn turn_to(&mut self, id: Option<&str>) {
        let Some(live) = &mut self.live else { return };
        let written = std::mem::take(&mut self.typed).text.clone();
        let mut left = std::mem::take(&mut self.tale);
        if let Some(before) = self.shown.take() {
            live.way.act(UiAction::Draft(before.clone(), written.clone()));
            left.draft = written;
            live.tales.insert(before, left);
        } else {
            live.draft = written;
        }
        if let Some(id) = id {
            live.unseen.remove(id);
            match live.tales.remove(id) {
                Some(tale) => self.tale = tale,
                None => live.way.act(UiAction::Open(id.to_owned())),
            }
            self.typed = typed(&self.tale.draft);
        } else {
            self.typed = typed(&live.draft);
        }
        self.shown = id.map(str::to_owned);
        self.tale.read_answer();
        self.look_up_changes();
        self.refresh();
    }

    /// Sends a message on, and begins its session when it is the first. Returns its place in the conversation.
    pub(crate) fn pass_on(&mut self, words: &str) -> usize {
        let now = clock();
        let Some(live) = &mut self.live else { return 0 };
        let (id, works) = match &self.shown {
            Some(id) => (id.clone(), live.is_at_work(id)),
            None => {
                let id = new_session_id();
                let folder = self.project.clone().unwrap_or_default();
                live.way.act(UiAction::Begin(id.clone(), folder.clone()));
                if let Some(mode) = live.mode.take() {
                    live.tell(&id, SessionAction::SetMode(mode));
                    self.tale.mode = Some(mode);
                }
                live.begun.insert(
                    0,
                    SavedSession {
                        id: id.clone(),
                        title: words.lines().next().unwrap_or_default().to_owned(),
                        folder: folder.to_string_lossy().into_owned(),
                        model: format!("{}/{}", live.config.provider, live.config.model),
                        turns: 1,
                        active_at: now.max(0) as u64,
                    },
                );
                live.draft.clear();
                self.shown = Some(id.clone());
                (id, false)
            }
        };
        let words = words.to_owned();
        let (note, action) = match (works, live.config.while_working) {
            (false, _) => (SENT, SessionAction::from_message(words.clone())),
            (true, WhileWorking::Steer) => (QUEUED, SessionAction::Steer(words.clone())),
            (true, WhileWorking::Queue) => (LATER, SessionAction::Queue(words.clone())),
        };
        live.tell(&id, action);
        let place = self.tale.send(words, note);
        self.refresh();
        place
    }

    /// Tells the session that shows, when one does.
    fn tell_shown(&self, action: SessionAction) {
        if let (Some(live), Some(id)) = (&self.live, &self.shown) {
            live.tell(id, action);
        }
    }

    pub(crate) fn reply(&self, number: u64, reply: ApprovalReply) {
        self.tell_shown(SessionAction::Approve(number, reply));
    }

    pub(crate) fn stop(&self) {
        self.tell_shown(SessionAction::Cancel);
    }

    /// Asks something of the server that is not about a session.
    pub(crate) fn act(&self, action: UiAction) {
        if let Some(live) = &self.live {
            live.way.act(action);
        }
    }

    pub(crate) fn try_again(&mut self) {
        self.tale
            .talk
            .retain(|part| !matches!(part, Part::Trouble(what) if what.again || what.cause != ErrorCause::Other));
        self.tell_shown(SessionAction::Retry);
    }

    /// Ends the wait before the provider is asked again.
    pub(crate) fn try_now(&mut self) {
        self.tale.again = None;
        self.tell_shown(SessionAction::TryNow);
    }

    pub(crate) fn tell_mode(&mut self, mode: PermissionMode) {
        if self.shown.is_some() {
            self.tale.mode = Some(mode);
            self.tell_shown(SessionAction::SetMode(mode));
        } else if let Some(live) = &mut self.live {
            live.mode = Some(mode);
        }
    }

    pub(crate) fn tell_effort(&mut self, level: Effort) {
        if let Some(live) = &mut self.live {
            live.config.effort = level;
            // The open sessions of the window follow the setting.
            live.way.act(UiAction::Save(vec![Setting::Effort(level)]));
        }
    }

    pub(crate) fn choose_model(&mut self, offer: Offer) {
        if self.shown.is_some() {
            self.tell_shown(SessionAction::SwitchModel(offer.model.clone()));
            self.tale.model = Some(offer.model.clone());
        }
        if let Some(live) = &mut self.live {
            live.config.provider.clone_from(&offer.model.provider);
            live.config.model.clone_from(&offer.model.id);
            live.way.act(UiAction::Save(vec![Setting::Model(offer.model)]));
        } else {
            self.choices.model = offer.name;
            self.choices.provider = offer.provider;
        }
        self.refresh();
    }
}
