//! What the windows of one session share: its events, its queue and the question it waits on.
//!
//! A session has two states. It rests, or it is at work, which includes waiting for an answer. Only
//! [`Live::tell`] puts it to work, and only [`Live::rest`] lets it rest, once nothing is left to do.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use ez_core::{ApprovalGate, LogError};
use ez_protocol::{
    ApprovalReply, Event, MemberState, PendingApproval, PermissionMode, Question, SessionAction, Standing, UiUpdate,
};
use tokio::sync::{mpsc, oneshot};

use crate::host::{Msg, Told, WindowId};

/// Where the news for one window goes.
pub(crate) type Updates = mpsc::UnboundedSender<UiUpdate>;

pub(super) struct Live {
    pub(super) id: String,
    host: mpsc::UnboundedSender<Msg>,
    state: Mutex<State>,
    /// Held while the changes of the session are read and sent.
    pub(super) sending_changes: Mutex<()>,
}

struct State {
    windows: Vec<(WindowId, Updates)>,
    at_work: bool,
    /// How many events of the log went to the windows.
    sent: usize,
    turn_started: Option<Instant>,
    asked: u64,
    question: Option<Open>,
    queue: VecDeque<Waiting>,
    mode: PermissionMode,
    branch: Option<String>,
}

/// A message waiting to be sent, and the window that sent it.
struct Waiting {
    text: String,
    from: Option<WindowId>,
}

/// A question nobody has answered yet.
struct Open {
    ask: PendingApproval,
    reply: oneshot::Sender<ApprovalReply>,
}

impl Live {
    /// A session with `sent` events behind it, and these messages still to send.
    pub(super) fn new(
        id: String,
        host: mpsc::UnboundedSender<Msg>,
        sent: usize,
        mode: PermissionMode,
        queue: Vec<String>,
    ) -> Self {
        let state = State {
            windows: Vec::new(),
            at_work: true,
            sent,
            turn_started: None,
            asked: 0,
            question: None,
            queue: queue.into_iter().map(|text| Waiting { text, from: None }).collect(),
            mode,
            branch: None,
        };
        Self {
            id,
            host,
            state: Mutex::new(state),
            sending_changes: Mutex::new(()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Shows the session in a window: everything so far, then whatever comes.
    pub(super) fn join(
        &self,
        window: WindowId,
        updates: Updates,
        draft: String,
        log: impl FnOnce() -> Result<Vec<Event>, LogError>,
    ) -> Result<(), LogError> {
        let mut state = self.lock();
        // An event is in the log before it gets here, so the log holds what was sent, or more.
        let mut events = log()?;
        events.truncate(state.sent);
        let standing = Standing {
            turn_ms: state.turn_started.map(|at| at.elapsed().as_millis() as u64),
            ask: state.question.as_ref().map(|open| open.ask.clone()),
            queue: state.queue.iter().map(|waiting| waiting.text.clone()).collect(),
            mode: state.mode,
            draft,
        };
        let _ = updates.send(UiUpdate::Replay {
            session_id: self.id.clone(),
            events: events.into_iter().map(for_screen).collect(),
            standing,
        });
        let _ = updates.send(UiUpdate::Branch(self.id.clone(), state.branch.clone()));
        state.add(window, updates);
        Ok(())
    }

    /// Says which branch the session works on, now and to a window that comes later.
    pub(super) fn on_branch(&self, branch: Option<String>) {
        let mut state = self.lock();
        state.send(&UiUpdate::Branch(self.id.clone(), branch.clone()));
        state.branch = branch;
    }

    /// Shows a session that has said nothing yet in the window that started it.
    pub(super) fn begin(&self, window: WindowId, updates: Updates) {
        self.lock().add(window, updates);
    }

    /// Takes the session off a window, and says whether it was on it.
    pub(super) fn part(&self, window: WindowId) -> bool {
        let mut state = self.lock();
        let before = state.windows.len();
        state.windows.retain(|(id, _)| *id != window);
        state.windows.len() < before
    }

    pub(super) fn is_shown(&self) -> bool {
        !self.lock().windows.is_empty()
    }

    pub(super) fn is_shown_in(&self, window: WindowId) -> bool {
        self.lock().windows.iter().any(|(id, _)| *id == window)
    }

    pub(super) fn is_at_work(&self) -> bool {
        self.lock().at_work
    }

    /// Whether it waits for an answer and no window shows the question.
    pub(super) fn waits_unseen(&self) -> bool {
        let state = self.lock();
        state.question.is_some() && state.windows.is_empty()
    }

    pub(super) fn has_question(&self) -> bool {
        self.lock().question.is_some()
    }

    pub(super) fn queue(&self) -> Vec<String> {
        self.lock().queue.iter().map(|waiting| waiting.text.clone()).collect()
    }

    /// Hands an action to the runner. From here on the session is at work.
    pub(super) fn tell(&self, runner: &mpsc::UnboundedSender<Told>, window: WindowId, action: SessionAction) {
        let mut state = self.lock();
        if let SessionAction::SetMode(mode) = action {
            state.mode = mode;
            state.send(&UiUpdate::Mode(self.id.clone(), mode));
        }
        state.at_work = true;
        let _ = runner.send(Told {
            window: Some(window),
            action,
        });
    }

    /// Lets the session rest, unless something came in the meantime.
    pub(super) fn rest(&self, actions: &mpsc::UnboundedReceiver<Told>, worked: bool) {
        let mut state = self.lock();
        if actions.is_empty() && state.at_work {
            state.at_work = false;
            let _ = self.host.send(Msg::Rested {
                session: self.id.clone(),
                worked,
            });
        }
    }

    /// Passes an event of the session on to its windows.
    pub(super) fn event(&self, event: &Event) {
        let mut state = self.lock();
        let idle = MemberState::Idle;
        if matches!(event, Event::SessionStarted { .. }) {
            // The log begins here.
            state.sent = 0;
        } else if matches!(event, Event::MessageUser { .. }) {
            state.turn_started.get_or_insert_with(Instant::now);
        } else if matches!(event, Event::SessionError { .. })
            || matches!(event, Event::Status { state, .. } if *state == idle)
        {
            state.turn_started = None;
        }
        state.sent += 1;
        state.send(&UiUpdate::Event(for_screen(event.clone())));
    }

    /// Sends news to every window that shows the session.
    pub(super) fn send(&self, update: &UiUpdate) {
        self.lock().send(update);
    }

    /// Gives a message that could not be sent back to the window that sent it, or another that still
    /// shows the session.
    pub(super) fn give_back(&self, from: Option<WindowId>, text: String) {
        let mut state = self.lock();
        if !state.send_one(from, UiUpdate::GiveBack(self.id.clone(), text.clone())) {
            state.queue.push_front(Waiting { text, from });
        }
    }

    /// Sends news to the window that sent it, or another that still shows the session.
    pub(super) fn send_one(&self, from: Option<WindowId>, update: UiUpdate) {
        self.lock().send_one(from, update);
    }

    pub(super) fn enqueue(&self, from: Option<WindowId>, text: String) {
        self.change_queue(|queue| queue.push_back(Waiting { text, from }));
    }

    /// Takes a message out of the queue, unless it was sent already.
    pub(super) fn unqueue(&self, text: &str) {
        self.change_queue(|queue| {
            if let Some(at) = queue.iter().position(|waiting| waiting.text == text) {
                queue.remove(at);
            }
        });
    }

    pub(super) fn clear_queue(&self) {
        self.change_queue(VecDeque::clear);
    }

    pub(super) fn next_queued(&self) -> Option<(Option<WindowId>, String)> {
        self.change_queue(VecDeque::pop_front)
            .map(|waiting| (waiting.from, waiting.text))
    }

    fn change_queue<T>(&self, change: impl FnOnce(&mut VecDeque<Waiting>) -> T) -> T {
        let mut state = self.lock();
        let before = state.queue.len();
        let result = change(&mut state.queue);
        if state.queue.len() != before {
            let queue = state.queue.iter().map(|waiting| waiting.text.clone()).collect();
            state.send(&UiUpdate::Queue(self.id.clone(), queue));
        }
        result
    }

    /// Hands an answer to the turn that asked. Only the first answer to a question counts.
    pub(super) fn answer(&self, number: u64, reply: ApprovalReply) {
        let mut state = self.lock();
        if let Some(open) = state.question.take_if(|open| open.ask.number == number) {
            let _ = open.reply.send(reply);
        }
    }

    /// Has the turn look at its open question again: it may be none by now.
    pub(super) fn recheck(&self) {
        if let Some(open) = self.lock().question.take() {
            let _ = open.reply.send(ApprovalReply::Recheck);
        }
    }
}

impl State {
    fn add(&mut self, window: WindowId, updates: Updates) {
        self.windows.retain(|(id, _)| *id != window);
        self.windows.push((window, updates));
    }

    /// A window that is gone stays until it parts: only then is it known what it leaves behind.
    fn send(&self, update: &UiUpdate) {
        for (_, updates) in &self.windows {
            let _ = updates.send(update.clone());
        }
    }

    /// Sends to the window that sent it when it is still there, else to the first one that is.
    /// Returns whether there was one.
    fn send_one(&self, to: Option<WindowId>, mut update: UiUpdate) -> bool {
        if let Some(id) = to
            && let Some((_, updates)) = self.windows.iter().find(|(window, _)| *window == id)
        {
            match updates.send(update) {
                Ok(()) => return true,
                Err(mpsc::error::SendError(unsent)) => update = unsent,
            }
        }
        for (id, updates) in &self.windows {
            if Some(*id) == to {
                continue;
            }
            match updates.send(update) {
                Ok(()) => return true,
                // This window closed a moment ago.
                Err(mpsc::error::SendError(unsent)) => update = unsent,
            }
        }
        false
    }
}

/// Takes a question off every window when the turn no longer waits for it, for whatever reason.
struct Asked<'a>(&'a Live);

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.question = None;
        state.send(&UiUpdate::Answered(self.0.id.clone()));
        let _ = self.0.host.send(Msg::Look);
    }
}

impl ApprovalGate for Live {
    async fn approve(&self, question: &Question) -> ApprovalReply {
        let (reply, answer) = oneshot::channel();
        let _asked = Asked(self);
        {
            let mut state = self.lock();
            state.asked += 1;
            let ask = PendingApproval {
                number: state.asked,
                question: question.clone(),
                open: false,
            };
            state.send(&UiUpdate::Ask(self.id.clone(), ask.clone()));
            state.question = Some(Open { ask, reply });
        }
        // A host that makes way does not wait for an answer nobody can give.
        let _ = self.host.send(Msg::Look);
        answer.await.unwrap_or(ApprovalReply::Deny)
    }
}

/// An event without its images, which no screen draws and which would be megabytes to send.
fn for_screen(mut event: Event) -> Event {
    if let Event::MessageUser { images, .. } = &mut event {
        images.clear();
    }
    event
}
