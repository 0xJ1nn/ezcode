//! Background Tokio session worker connecting `ez-tui` actions to `ez-core::Session`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ez_core::clock::{new_session_id, unix_secs};
use ez_core::config::Config;
use ez_core::secrets::{KeychainStore, SecretStore};
use ez_core::{ApprovalGate, ApprovalReply, CompactEnd, EventBus, Question, Session, SessionStore, Setting};
use ez_models::{Catalog, default_catalog_cache_path};
use ez_protocol::{Event, ModelId};
use ez_tui::store::PendingApproval;
use ez_tui::{TuiBridge, UiAction, UiUpdate};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::commands::collect_doctor_rows;
use crate::providers::connect;
use crate::rewind_view::rewind_points;
use crate::tools_adapter::BuiltinTools;
use crate::tui_session::session_setup;

struct ChannelGate {
    updates: mpsc::UnboundedSender<UiUpdate>,
    pending: Arc<Mutex<Option<oneshot::Sender<ApprovalReply>>>>,
}

impl ApprovalGate for ChannelGate {
    async fn approve(&self, question: &Question) -> ApprovalReply {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut slot) = self.pending.lock() {
            *slot = Some(tx);
        }
        let _ = self.updates.send(UiUpdate::ApprovalRequest(PendingApproval {
            question: question.clone(),
            open: false,
        }));
        rx.await.unwrap_or(ApprovalReply::Deny)
    }
}

struct WorkerState {
    cwd: PathBuf,
    /// The config this run uses.
    cfg: Config,
    /// The config as the files have it.
    saved: Config,
    bus: EventBus,
    store: Option<SessionStore>,
    session: Option<Session>,
    pending_approval: Arc<Mutex<Option<oneshot::Sender<ApprovalReply>>>>,
    cancel: CancellationToken,
    queued: VecDeque<String>,
    updates: mpsc::UnboundedSender<UiUpdate>,
    turn_done_tx: mpsc::UnboundedSender<(u64, Session)>,
    generation: u64,
}

/// Spawns the background session worker thread and returns a [`TuiBridge`] for `ez-tui`.
pub fn spawn_worker(cfg: Config, saved: Config, cwd: PathBuf, resume_id: Option<String>) -> TuiBridge {
    let (action_tx, action_rx) = mpsc::unbounded_channel();
    let (update_tx, update_rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Runtime::new() else {
            return;
        };
        rt.block_on(run_worker(cfg, saved, cwd, resume_id, action_rx, update_tx));
    });
    TuiBridge {
        actions: action_tx,
        updates: update_rx,
    }
}

async fn run_worker(
    cfg: Config,
    saved: Config,
    cwd: PathBuf,
    resume_id: Option<String>,
    mut actions: mpsc::UnboundedReceiver<UiAction>,
    updates: mpsc::UnboundedSender<UiUpdate>,
) {
    let bus = EventBus::default();
    let mut bus_rx = bus.subscribe();
    let fwd = updates.clone();
    tokio::spawn(async move {
        while let Some(event) = bus_rx.recv().await {
            let _ = fwd.send(UiUpdate::Event(event));
        }
    });
    let store = ez_core::session_log::default_sessions_dir().and_then(|dir| SessionStore::open(dir).ok());
    let (turn_done_tx, mut turn_done_rx) = mpsc::unbounded_channel();
    let initial_id = resume_id.clone().unwrap_or_else(new_session_id);
    let session = Session::start(session_setup(initial_id, &cwd, &cfg, bus.clone(), store.clone()));
    let mut state = WorkerState {
        cwd,
        cfg,
        saved,
        bus,
        store,
        session: Some(session),
        pending_approval: Arc::new(Mutex::new(None)),
        cancel: CancellationToken::new(),
        queued: VecDeque::new(),
        updates,
        turn_done_tx,
        generation: 1,
    };
    if let Some(id) = resume_id {
        load_session_into_state(&mut state, &id);
    }
    push_sessions_list(&state);
    spawn_catalog_refresh(state.updates.clone());
    loop {
        tokio::select! {
            Some((turn_gen, finished)) = turn_done_rx.recv() => {
                if turn_gen == state.generation {
                    state.session = Some(finished);
                    push_sessions_list(&state);
                    if let Some(next) = state.queued.pop_front() {
                        start_turn(&mut state, Start::Prompt(next));
                    }
                }
            }
            maybe_action = actions.recv() => {
                let Some(action) = maybe_action else {
                    state.cancel.cancel();
                    break;
                };
                handle_action(&mut state, action);
            }
        }
    }
}

fn handle_action(state: &mut WorkerState, action: UiAction) {
    match action {
        UiAction::SubmitPrompt(text) => {
            if state.session.is_some() {
                start_turn(state, Start::Prompt(text));
            } else {
                state.queued.push_back(text);
            }
        }
        UiAction::Approve(reply) => {
            if let Ok(mut slot) = state.pending_approval.lock()
                && let Some(tx) = slot.take()
            {
                let _ = tx.send(reply);
            }
        }
        UiAction::Retry => start_turn(state, Start::Again),
        UiAction::Cancel => state.cancel.cancel(),
        UiAction::ListRewind => list_rewind(state),
        UiAction::RewindTo(turn) => rewind_session(state, turn),
        UiAction::SwitchModel { provider, id } => {
            if state.cfg.provider != provider {
                state.cfg.base_url = None;
            }
            state.cfg.provider = provider.clone();
            state.cfg.model = id.clone();
            if let Some(session) = state.session.as_mut() {
                session.model = ModelId { provider, id };
            }
        }
        UiAction::SetMode(mode) => {
            state.cfg.permissions.mode = mode;
            if let Some(session) = state.session.as_mut() {
                session.controls().set_mode(mode);
            }
        }
        UiAction::Save(settings) => save_settings(state, settings),
        UiAction::SaveKey { provider, key } => save_provider_key(state, &provider, &key),
        UiAction::ResumeSession(id) => load_session_into_state(state, &id),
        UiAction::ForkSession(id) => fork_session(state, &id),
        UiAction::DeleteSession(id) => delete_session(state, &id),
        UiAction::NewSession => {
            state.cancel.cancel();
            state.generation = state.generation.wrapping_add(1);
            state.queued.clear();
            state.session = Some(Session::start(session_setup(
                new_session_id(),
                &state.cwd,
                &state.cfg,
                state.bus.clone(),
                state.store.clone(),
            )));
        }
        UiAction::Compact => start_turn(state, Start::Compact),
        UiAction::RerunDoctor => {
            let rows = collect_doctor_rows(&state.cwd);
            let _ = state.updates.send(UiUpdate::DoctorRows(rows));
        }
    }
}

/// Applies settings now, and writes them against what the files say, not against what a flag or a
/// switch made of it for this run.
fn save_settings(state: &mut WorkerState, settings: Vec<Setting>) {
    let mut next = state.saved.clone();
    for setting in settings {
        setting.clone().apply(&mut next);
        setting.apply(&mut state.cfg);
    }
    if let Some(session) = state.session.as_ref() {
        session.controls().set_mode(state.cfg.permissions.mode);
    }
    let Some(path) = Config::user_path() else {
        return;
    };
    match state.saved.save_changes(&next, &path) {
        Ok(()) => state.saved = next,
        Err(error) => toast(state, "cannot save config", Some(error.to_string()), true),
    }
}

/// What a turn starts from.
enum Start {
    Prompt(String),
    Again,
    Compact,
}

fn start_turn(state: &mut WorkerState, start: Start) {
    let Some(mut session) = state.session.take() else {
        return;
    };
    let provider = match connect(&state.cfg.provider, state.cfg.base_url.as_deref()) {
        Ok(provider) => provider,
        Err(error) => {
            let _ = state.updates.send(UiUpdate::Event(Event::SessionError {
                session_id: session.id.clone(),
                message: error.to_string(),
                retryable: false,
            }));
            state.session = Some(session);
            return;
        }
    };
    let cancel = CancellationToken::new();
    state.cancel = cancel.clone();
    let gate = ChannelGate {
        updates: state.updates.clone(),
        pending: Arc::clone(&state.pending_approval),
    };
    let done = state.turn_done_tx.clone();
    let turn_gen = state.generation;
    tokio::spawn(async move {
        let tools = BuiltinTools::default();
        match start {
            Start::Prompt(text) => {
                session.run_turn(&text, &provider, &tools, &gate, cancel).await;
            }
            Start::Again => {
                session.continue_turn(&provider, &tools, &gate, cancel).await;
            }
            Start::Compact => {
                let note = match session.compact(&provider, &tools, cancel).await {
                    CompactEnd::Done => None,
                    CompactEnd::Nothing => Some("there is nothing to sum up yet".to_owned()),
                    CompactEnd::Stopped => Some("stopped; the conversation is as it was".to_owned()),
                    CompactEnd::Failed(message) => Some(format!("could not sum up: {message}")),
                };
                if let Some(note) = note {
                    let _ = gate.updates.send(UiUpdate::Notice(note));
                }
            }
        }
        let _ = done.send((turn_gen, session));
    });
}

fn spawn_catalog_refresh(updates: mpsc::UnboundedSender<UiUpdate>) {
    tokio::spawn(async move {
        let cache = default_catalog_cache_path();
        let mut catalog = Catalog::load(cache.as_deref(), None);
        if catalog.refresh(cache.as_deref()).await.is_ok() {
            let _ = updates.send(UiUpdate::Catalog(catalog));
        }
    });
}

fn rewind_session(state: &mut WorkerState, turn: u64) {
    let Some(session) = state.session.as_mut() else {
        toast(
            state,
            "wait for the turn to finish",
            Some("or stop it with esc".to_owned()),
            true,
        );
        return;
    };
    if session.rewind(turn) {
        push_sessions_list(state);
    }
}

fn list_rewind(state: &WorkerState) {
    let Some(session) = state.session.as_ref() else {
        toast(
            state,
            "wait for the turn to finish",
            Some("or stop it with esc".to_owned()),
            true,
        );
        return;
    };
    let _ = state.updates.send(UiUpdate::RewindPoints(rewind_points(session)));
}

fn save_provider_key(state: &WorkerState, provider: &str, key: &str) {
    match KeychainStore.set(provider, key) {
        Ok(()) => {
            toast(
                state,
                &format!("saved {provider} key"),
                Some("stored in OS keychain".to_owned()),
                false,
            );
            let rows = collect_doctor_rows(&state.cwd);
            let _ = state.updates.send(UiUpdate::DoctorRows(rows));
        }
        Err(err) => toast(state, "keychain error", Some(err.to_string()), true),
    }
}

fn load_session_into_state(state: &mut WorkerState, id: &str) {
    let Some(store) = state.store.clone() else {
        return;
    };
    match store.load(id) {
        Ok(events) => {
            let setup = session_setup(id.to_owned(), &state.cwd, &state.cfg, state.bus.clone(), Some(store));
            state.session = Some(Session::resume(setup, &events));
            let _ = state.updates.send(UiUpdate::ReplaceTranscript {
                session_id: id.to_owned(),
                events,
            });
        }
        Err(err) => toast(state, "cannot resume session", Some(err.to_string()), true),
    }
}

fn fork_session(state: &WorkerState, id: &str) {
    let Some(store) = &state.store else {
        return;
    };
    let target = format!("{id}-fork-{}", unix_secs());
    match store.fork(id, &target) {
        Ok(_) => {
            toast(state, "session forked", Some(target), false);
            push_sessions_list(state);
        }
        Err(err) => toast(state, "cannot fork session", Some(err.to_string()), true),
    }
}

fn delete_session(state: &WorkerState, id: &str) {
    let Some(store) = &state.store else {
        return;
    };
    match store.delete(id) {
        Ok(()) => {
            toast(state, "session deleted", Some(id.to_owned()), false);
            push_sessions_list(state);
        }
        Err(err) => toast(state, "cannot delete session", Some(err.to_string()), true),
    }
}

fn push_sessions_list(state: &WorkerState) {
    if let Some(store) = &state.store {
        let _ = state
            .updates
            .send(UiUpdate::Sessions(crate::saved_sessions::saved_sessions(store)));
    }
}

fn toast(state: &WorkerState, text: &str, sub: Option<String>, error: bool) {
    let _ = state.updates.send(UiUpdate::Toast {
        text: text.to_owned(),
        sub,
        error,
    });
}
