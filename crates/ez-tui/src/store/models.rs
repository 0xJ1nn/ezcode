//! Which models and providers there are to pick from.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};

use ez_models::local_address;
use ez_protocol::{
    Effort, ErrorCause, Event, MemberState, ModelEntry, ModelId, SessionAction, Thinking, Thinks, UiAction,
};

use crate::store::{AppState, Screen};

/// What stands where a model's name would, while none is picked.
pub const NO_MODEL: &str = "no model yet";

/// What a check of the setup says about a server that answers without a key.
pub(crate) const ANSWERING: &str = "answering";

/// What the model on screen lets the user choose. Kept between frames, because finding a model that is not in the
/// list takes a search of all of it.
pub(super) struct Choice {
    /// The list it was found in. A changed list is at another address, and this one is not used again.
    list: Weak<BTreeMap<String, ModelEntry>>,
    model: ModelId,
    thinks: Thinks,
}

impl AppState {
    /// The model on screen by name.
    pub fn model_name(&self) -> &str {
        self.model_label(&self.view.model)
    }

    /// Display name for any model id, falling back to its raw id.
    pub fn model_label<'a>(&'a self, model: &'a ModelId) -> &'a str {
        if model.id.is_empty() {
            return NO_MODEL;
        }
        let label = self.catalog.get(model).map(|entry| entry.label.trim());
        label.filter(|label| !label.is_empty()).unwrap_or(&model.id)
    }

    /// How hard the model on screen thinks, in a word. `None` for a model without a choice.
    pub fn effort_in_use(&mut self) -> Option<&'static str> {
        let model = &self.view.model;
        let is_known =
            |known: &&Choice| known.model == *model && known.list.as_ptr() == Arc::as_ptr(&self.catalog.entries);
        if self.choice.as_ref().filter(is_known).is_none() {
            self.choice = Some(Choice {
                list: Arc::downgrade(&self.catalog.entries),
                model: model.clone(),
                thinks: self
                    .catalog
                    .closest(model)
                    .map(|entry| entry.thinks.clone())
                    .unwrap_or_default(),
            });
        }
        let thinks = &self.choice.as_ref()?.thinks;
        match thinks.ask(self.effort) {
            Thinking::On { level, .. } => Some(level.unwrap_or(self.effort.max(Effort::Low)).name()),
            Thinking::Off => Some("no thinking"),
            Thinking::Unsaid => thinks.can_stop.then_some("thinking"),
        }
    }

    /// Puts the configured model in the catalog when the catalog does not know it.
    pub fn keep_own_model(&mut self) {
        if let Some(own) = &self.own_model {
            let known = self.catalog.get(&own.model_id());
            // A server on this computer may tell what its model can hold at most, not what it is set to.
            let untold = known.is_some_and(|known| known.context_window == 0);
            let set = own.context_window > 0 && (untold || local_address(&own.provider).is_some());
            let entry = match known {
                None => own.clone(),
                Some(known) if set => ModelEntry {
                    context_window: own.context_window,
                    ..known.clone()
                },
                Some(_) => return,
            };
            self.catalog.merge(vec![entry]);
        }
    }

    /// Every provider named in the catalog, the config, or the entries, in alphabetical order.
    pub fn offered(&self) -> Vec<String> {
        let mut names: BTreeSet<&str> = self.catalog.providers.keys().map(String::as_str).collect();
        names.extend(self.catalog.entries.values().map(|entry| entry.provider.as_str()));
        names.extend(self.provider_configs.keys().map(String::as_str));
        if !self.start.1.provider.is_empty() {
            names.insert(&self.start.1.provider);
        }
        if let Some(own) = &self.own_model
            && !own.provider.is_empty()
        {
            names.insert(&own.provider);
        }
        names.into_iter().map(str::to_owned).collect()
    }

    /// Whether a provider has a key. `None` when it was not looked at.
    pub fn has_key(&self, provider: &str) -> Option<bool> {
        let mut checks = self.doctor_rows.iter();
        let check = checks.find(|(group, name, ..)| group == "models" && name == provider);
        // A server that only answers passes too, without a key.
        check.map(|(_, _, status, detail)| *status == "pass" && detail != ANSWERING)
    }

    /// The providers a key can be added for, in alphabetical order.
    pub fn providers(&self) -> Vec<(String, &'static str)> {
        self.offered()
            .into_iter()
            .map(|name| {
                let how = if self.provider_is_local(&name) {
                    "local (no key)"
                } else if name == "openai" {
                    "API key or ChatGPT plan"
                } else if (self.provider_configs.contains_key(&name)
                    || self.own_model.as_ref().is_some_and(|own| own.provider == name))
                    && !self.catalog.providers.contains_key(&name)
                {
                    "API key, from your config"
                } else {
                    "API key"
                };
                (name, how)
            })
            .collect()
    }

    /// Opens the list at the model in use.
    pub fn open_models(&mut self) {
        self.open_screen(Screen::Models);
        self.query.clear();
        self.keep_own_model();
        self.pick_first();
        // Asked every time: keys and models may have changed since the picker was last open.
        self.push_action(UiAction::RerunDoctor);
    }

    /// Force-refreshes the upstream model catalog and provider diagnostics right now.
    pub fn refresh_models(&mut self) {
        self.push_action(UiAction::RefreshModels);
        self.push_action(UiAction::RerunDoctor);
        self.toast = Some(("refreshing models…".to_owned(), None, false));
    }

    /// Starts browser OAuth sign-in for `provider` directly from the TUI.
    pub fn start_oauth(&mut self, provider: &str) {
        self.close_login();
        self.push_action(UiAction::OAuthLogin {
            provider: provider.to_owned(),
        });
        let label = if provider == "openai" { "ChatGPT" } else { provider };
        self.toast = Some((
            format!("signing in with {label}…"),
            Some("finish in your browser".to_owned()),
            false,
        ));
    }

    /// Puts a message back in the prompt of the session that could not send it.
    pub fn give_back(&mut self, id: &str, text: String) {
        if self.view.id == id && self.view.input.is_empty() {
            self.insert_paste(&text);
        } else if let Some(view) = self.session_mut(id) {
            // Something else is being written there by now, so it waits in the queue.
            view.queued.push(text.clone());
            self.push_action(UiAction::Session(id.to_owned(), SessionAction::Queue(text)));
        }
    }

    /// Asks for the key a session needs, and for the address first when there is none. Whoever is busy elsewhere finds the reason in the session instead.
    pub fn needs_key(&mut self, session_id: String, provider: &str, message: String) {
        if self.view.id == session_id && self.screen == Screen::Session {
            self.open_models();
            self.pick_key_of(Some(provider));
            self.open_provider_form(provider);
            self.key_awaited = true;
            self.toast = None;
            // Sending began a turn, and there will be none.
            self.view.member_state = MemberState::Idle;
            return;
        }
        let id = session_id.clone();
        self.apply_event(Event::SessionError {
            session_id,
            message,
            retryable: false,
            retry_after_ms: None,
            cause: ErrorCause::Other,
        });
        if let Some(view) = self.session_mut(&id) {
            view.key_error = true;
        }
    }

    /// Opens the picker when there is no model to send a message to. The message stays in the prompt.
    pub(super) fn needs_model(&mut self, text: &str) -> bool {
        if !self.view.model.id.is_empty() {
            return false;
        }
        if self.view.input.is_empty() {
            self.insert_paste(text);
        }
        let hint = Some("your message waits in the prompt".to_owned());
        self.toast = Some(("pick a model first".to_owned(), hint, false));
        self.open_models();
        true
    }
}
