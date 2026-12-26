//! Which models and providers there are to pick from.

use std::collections::BTreeSet;

use ez_models::{Catalog, ModelEntry, local_address};
use ez_protocol::{Event, MemberState};

use crate::store::{AppState, Screen, SessionAction, UiAction};

/// What stands where a model's name would, while none is picked.
pub const NO_MODEL: &str = "no model yet";

impl AppState {
    /// The model on screen by name.
    pub fn model_name(&self) -> &str {
        let id = self.view.model.id.as_str();
        if id.is_empty() { NO_MODEL } else { id }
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

    /// The models that fit what is written in the picker, by provider and id.
    pub fn models_found(&self) -> Vec<&ModelEntry> {
        matching(&self.catalog, &self.query, &self.offered())
    }

    /// Every provider named in the catalog, the config, or the entries, in alphabetical order.
    pub fn offered(&self) -> Vec<String> {
        let mut names: BTreeSet<&str> = self.catalog.providers.keys().map(String::as_str).collect();
        names.extend(self.catalog.entries.values().map(|entry| entry.provider.as_str()));
        names.extend(self.provider_configs.keys().map(String::as_str));
        if !self.start.1.provider.is_empty() {
            names.insert(&self.start.1.provider);
        }
        if let Some(own) = &self.own_model {
            names.insert(&own.provider);
        }
        names.into_iter().map(str::to_owned).collect()
    }

    /// Has the setup checked, unless it was, to know which providers have a key. `None` when it was not looked at.
    pub fn has_key(&self, provider: &str) -> Option<bool> {
        let mut checks = self.doctor_rows.iter();
        let check = checks.find(|(group, name, ..)| group == "models" && name == provider);
        // A server that only answers passes too, without a key.
        check.map(|(_, _, status, detail)| *status == "pass" && detail == "configured")
    }

    /// The providers a key can be added for, in alphabetical order.
    pub fn providers(&self) -> Vec<(String, &'static str)> {
        self.offered()
            .into_iter()
            .map(|name| {
                let how = if self.provider_is_local(&name) {
                    "local (no key)"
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

    /// Opens the picker with the current model picked.
    pub fn open_models(&mut self) {
        self.open_screen(Screen::Models);
        self.tab = 0;
        self.selected = 0;
        self.query.clear();
        self.keep_own_model();
        let current = self.view.model.clone();
        self.selected = self
            .models_found()
            .iter()
            .position(|entry| entry.model_id() == current)
            .unwrap_or(0);
        self.look_for_keys();
    }

    /// Has the setup checked, unless it was, to know which providers have a key.
    pub(super) fn look_for_keys(&mut self) {
        if self.doctor_rows.is_empty() {
            self.push_action(UiAction::RerunDoctor);
        }
    }

    /// Takes what a check of the setup found. The picked model stays picked.
    pub fn checked(&mut self, rows: Vec<(String, String, &'static str, String)>) {
        let picked = (self.screen == Screen::Models)
            .then(|| self.models_found().get(self.selected).map(|entry| entry.model_id()))
            .flatten();
        self.doctor_rows = rows;
        if let Some(picked) = picked {
            let mut found = self.models_found().into_iter();
            self.selected = found.position(|entry| entry.model_id() == picked).unwrap_or(0);
        }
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
            let place = self.providers().iter().position(|(name, _)| name == provider);
            self.open_screen(Screen::Login);
            self.query.clear();
            self.selected = place.map_or(0, |index| index + 1);
            self.close_login();
            self.open_provider_form(provider);
            self.key_awaited = true;
            self.look_for_keys();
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

/// The entries of these providers whose name has every word of `query` in it, by provider and id. There are
/// thousands, so call it once a frame.
pub fn matching<'a>(catalog: &'a Catalog, query: &str, providers: &[String]) -> Vec<&'a ModelEntry> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let allowed: BTreeSet<&str> = providers.iter().map(String::as_str).collect();
    let mut found: Vec<&ModelEntry> = catalog
        .entries
        .values()
        .filter(|entry| allowed.contains(entry.provider.as_str()))
        .collect();
    if !words.is_empty() {
        found.retain(|entry| {
            let name = format!("{}/{} {}", entry.provider, entry.id, entry.label).to_lowercase();
            words.iter().all(|word| name.contains(word))
        });
    }
    let before = |a: &&ModelEntry, b: &&ModelEntry| a.provider.cmp(&b.provider).then_with(|| a.id.cmp(&b.id)).is_le();
    if !found.iter().is_sorted_by(|a, b| before(a, b)) {
        found.sort_unstable_by(|a, b| a.provider.cmp(&b.provider).then_with(|| a.id.cmp(&b.id)));
    }
    found
}
