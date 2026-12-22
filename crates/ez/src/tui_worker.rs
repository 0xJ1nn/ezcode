//! Background Tokio session worker connecting `ez-tui` actions to `ez-core::Session`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ez_core::config::Config;
use ez_core::secrets::{KeychainStore, SecretStore};
use ez_core::{ApprovalGate, ApprovalReply, EventBus, Session, SessionStore};
use ez_models::{Catalog, default_catalog_cache_path};
use ez_protocol::{Event, MemberState, ModelId};
use ez_tui::store::PendingApproval;
use ez_tui::{TuiBridge, UiAction, UiUpdate};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::commands::{ProviderTarget, collect_doctor_rows, resolve_required_key, run_provider_turn};
use crate::tools_adapter::BuiltinTools;
use crate::tui_session::{events_to_messages, make_session, new_session_id, now_secs};

struct ChannelGate {
    updates: mpsc::UnboundedSender<UiUpdate>,
    pending: Arc<Mutex<Option<oneshot::Sender<ApprovalReply>>>>,
}

impl ApprovalGate for ChannelGate {
    async fn approve(&self, summary: &str, untrusted: bool) -> ApprovalReply {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut slot) = self.pending.lock() {
            *slot = Some(tx);
        }
        let _ = self.updates.send(UiUpdate::ApprovalRequest(PendingApproval {
            summary: summary.to_owned(),
            untrusted,
        }));
        rx.await.unwrap_or(ApprovalReply::Deny)
    }
}

struct WorkerState {
    cwd: PathBuf,
    cfg: Config,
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
pub fn spawn_worker(cfg: Config, cwd: PathBuf, resume_id: Option<String>) -> TuiBridge {
    let (action_tx, action_rx) = mpsc::unbounded_channel();
    let (update_tx, update_rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Runtime::new() else {
            return;
        };
        rt.block_on(run_worker(cfg, cwd, resume_id, action_rx, update_tx));
    });
    TuiBridge {
        actions: action_tx,
        updates: update_rx,
    }
}

async fn run_worker(
    cfg: Config,
    cwd: PathBuf,
    resume_id: Option<String>,
    mut actions: mpsc::UnboundedReceiver<UiAction>,
    updates: mpsc::UnboundedSender<UiUpdate>,
) {
    let bus = EventBus::default();
    let mut bus_rx = bus.subscribe();
    let fwd = updates.clone();
    tokio::spawn(async move {
        while let Ok(event) = bus_rx.recv().await {
            let _ = fwd.send(UiUpdate::Event(event));
        }
    });
    let store = ez_core::session_log::default_sessions_dir().and_then(|dir| SessionStore::open(dir).ok());
    let (turn_done_tx, mut turn_done_rx) = mpsc::unbounded_channel();
    let initial_id = resume_id.clone().unwrap_or_else(new_session_id);
    let session = make_session(&initial_id, &cwd, &cfg, bus.clone(), store.clone());
    let mut state = WorkerState {
        cwd,
        cfg,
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
                        start_turn(&mut state, next);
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
                start_turn(state, text);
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
        UiAction::Cancel => state.cancel.cancel(),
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
                session.permissions.mode = mode;
            }
        }
        UiAction::SaveConfig {
            look,
            motion,
            layout,
            mouse,
            timestamps,
            permission_mode,
            provider,
            model,
            onboarded,
            styles,
        } => {
            state.cfg.look = look;
            state.cfg.motion = motion;
            state.cfg.layout = layout;
            state.cfg.mouse = mouse;
            state.cfg.timestamps = timestamps;
            state.cfg.permissions.mode = permission_mode;
            state.cfg.provider = provider;
            state.cfg.model = model;
            state.cfg.onboarded = onboarded;
            state.cfg.styles = styles;
            if let Some(path) = Config::user_path() {
                match state.cfg.save(&path) {
                    Ok(()) => {}
                    Err(err) => toast(state, "cannot save config", Some(err.to_string()), true),
                }
            }
        }
        UiAction::SaveKey { provider, key } => save_provider_key(state, &provider, &key),
        UiAction::ResumeSession(id) => load_session_into_state(state, &id),
        UiAction::ForkSession(id) => fork_session(state, &id),
        UiAction::DeleteSession(id) => delete_session(state, &id),
        UiAction::NewSession => {
            state.cancel.cancel();
            state.generation = state.generation.wrapping_add(1);
            state.queued.clear();
            let id = new_session_id();
            state.session = Some(make_session(
                &id,
                &state.cwd,
                &state.cfg,
                state.bus.clone(),
                state.store.clone(),
            ));
        }
        UiAction::Compact => compact_session(state),
        UiAction::RerunDoctor => {
            let rows = collect_doctor_rows(&state.cwd);
            let _ = state.updates.send(UiUpdate::DoctorRows(rows));
        }
    }
}

fn start_turn(state: &mut WorkerState, prompt: String) {
    let key = match resolve_required_key(&state.cfg.provider, state.cfg.base_url.as_deref()) {
        Ok(key) => key,
        Err(err) => {
            let session_id = state
                .session
                .as_ref()
                .map_or_else(|| "session".to_owned(), |s| s.id.clone());
            let _ = state.updates.send(UiUpdate::Event(Event::SessionError {
                session_id: session_id.clone(),
                message: err.to_string(),
                retryable: false,
            }));
            let _ = state.updates.send(UiUpdate::Event(Event::Status {
                session_id,
                member: "solo".to_owned(),
                state: MemberState::Idle,
            }));
            return;
        }
    };
    let Some(mut session) = state.session.take() else {
        return;
    };
    let cancel = CancellationToken::new();
    state.cancel = cancel.clone();
    let provider_name = state.cfg.provider.clone();
    let base_url = state.cfg.base_url.clone();
    let gate = ChannelGate {
        updates: state.updates.clone(),
        pending: Arc::clone(&state.pending_approval),
    };
    let done_tx = state.turn_done_tx.clone();
    let err_updates = state.updates.clone();
    let turn_gen = state.generation;
    tokio::spawn(async move {
        let tools = BuiltinTools::default();
        let target = ProviderTarget {
            name: &provider_name,
            base_url: base_url.as_deref(),
            api_key: &key,
        };
        let session_id = session.id.clone();
        if let Err(message) = run_provider_turn(target, &mut session, &prompt, &tools, &gate, cancel).await {
            let _ = err_updates.send(UiUpdate::Event(Event::SessionError {
                session_id: session_id.clone(),
                message,
                retryable: false,
            }));
            let _ = err_updates.send(UiUpdate::Event(Event::Status {
                session_id,
                member: "solo".to_owned(),
                state: MemberState::Idle,
            }));
        }
        let _ = done_tx.send((turn_gen, session));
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
        toast(state, "wait for the active turn to finish", None, true);
        return;
    };
    let outcome = session.checkpoints.rewind(turn, false);
    let msg = if outcome.skipped_conflicts.is_empty() {
        format!("rewound to turn {turn} · {} file(s) restored", outcome.restored.len())
    } else {
        format!(
            "rewound to turn {turn} · {} restored, {} conflicted and kept",
            outcome.restored.len(),
            outcome.skipped_conflicts.len()
        )
    };
    let _ = state.updates.send(UiUpdate::Notice(msg));
}

fn compact_session(state: &mut WorkerState) {
    let Some(session) = state.session.as_mut() else {
        return;
    };
    if let Some(compacted) = ez_core::compact::compact_messages(&session.messages, 4) {
        session.messages = compacted.messages;
        let _ = state.updates.send(UiUpdate::Notice(format!(
            "compacted older turns (~{} tokens reclaimed)",
            compacted.saved_tokens
        )));
    } else {
        let _ = state
            .updates
            .send(UiUpdate::Notice("transcript is short; nothing to compact".to_owned()));
    }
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
            let mut session = make_session(id, &state.cwd, &state.cfg, state.bus.clone(), Some(store));
            session.messages.extend(events_to_messages(&events));
            state.session = Some(session);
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
    let target = format!("{id}-fork-{}", now_secs());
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
        let list = store
            .list()
            .into_iter()
            .map(|s| (s.id, s.title, s.model, s.turns))
            .collect();
        let _ = state.updates.send(UiUpdate::Sessions(list));
    }
}

fn toast(state: &WorkerState, text: &str, sub: Option<String>, error: bool) {
    let _ = state.updates.send(UiUpdate::Toast {
        text: text.to_owned(),
        sub,
        error,
    });
}
