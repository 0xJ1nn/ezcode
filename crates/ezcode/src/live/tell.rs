//! What you do in the window, passed on to the server.

use ez_protocol::{
    ApprovalReply, Effort, ErrorCause, PermissionMode, Plan, SavedSession, SessionAction, Setting, UiAction,
    WhileWorking, new_session_id,
};

use rune::Tx;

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
        self.look_up_view();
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

    /// Has the open plan built in a mode, which the session is in from then on.
    pub(crate) fn build_plan(&mut self, mode: PermissionMode, tx: &mut Tx) {
        let Some(id) = self.tale.open_plan().map(|open| open.id.clone()) else {
            return;
        };
        if self.works() {
            return self.say("Still working. Wait for it, or stop it with esc.".to_owned(), true, tx);
        }
        self.set_mode(mode);
        self.tell_shown(SessionAction::BuildPlan(id));
    }

    /// Puts the open plan away, or first the changes to it. Says whether there was one.
    pub(crate) fn leave_plan(&mut self) -> bool {
        if self.tale.edit.take().is_some() {
            return true;
        }
        let id = self.tale.open_plan().map(|open| open.id.clone());
        let found = id.is_some();
        if let Some(id) = id {
            self.tell_shown(SessionAction::PutPlanAway(id));
        }
        found
    }

    /// Opens a plan again that was put away.
    pub(crate) fn show_plan(&self, id: &str) {
        self.tell_shown(SessionAction::ShowPlan(id.to_owned()));
    }

    /// Keeps the changes to the open plan.
    pub(crate) fn save_plan(&mut self) {
        let Some(edit) = self.tale.edit.take() else { return };
        let Some(open) = self.tale.open_plan() else { return };
        let plan = Plan {
            steps: edit.steps(),
            ..open.plan.clone()
        };
        if plan != open.plan {
            self.tell_shown(SessionAction::EditPlan(edit.id, plan));
        }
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
