//! Which models and providers there are to pick from.

use ez_models::{Catalog, ModelEntry, local_address};
use ez_protocol::{Event, MemberState};

use crate::input::actions::PROVIDERS;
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
            let set = own.context_window > 0 && local_address(&own.provider).is_some();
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

    /// The models that fit what is written in the picker. Every word has to be in the name.
    pub fn models_found(&self) -> Vec<&ModelEntry> {
        matching(&self.catalog, &self.query, &self.offered())
    }

    /// The providers whose models the picker lists, those with a key first. The catalog has hundreds more, and
    /// `ez` knows no address for them.
    pub fn offered(&self) -> Vec<String> {
        let mut names: Vec<String> = self.providers().into_iter().map(|(name, _)| name).collect();
        names.sort_by_key(|name| self.has_key(name) != Some(true));
        names
    }

    /// What the last check of the setup says about a provider's key. `None` when it was not looked at.
    pub fn has_key(&self, provider: &str) -> Option<bool> {
        let mut checks = self.doctor_rows.iter();
        let check = checks.find(|(group, name, ..)| group == "models" && name == provider);
        check.map(|(_, _, status, _)| *status == "pass")
    }

    /// The providers a key can be added for: the known ones, and the one in the config.
    pub fn providers(&self) -> Vec<(String, &'static str)> {
        let mut all: Vec<(String, &str)> = PROVIDERS.iter().map(|(name, how)| ((*name).to_owned(), *how)).collect();
        if let Some(own) = &self.own_model
            && !all.iter().any(|(name, _)| *name == own.provider)
        {
            all.push((own.provider.clone(), "API key, from your config"));
        }
        all
    }

    /// Has the setup checked, unless it was, to know which providers have a key.
    pub(super) fn look_for_keys(&mut self) {
        if self.doctor_rows.is_empty() {
            self.push_action(UiAction::RerunDoctor);
        }
    }

    /// Takes what a check of the setup found. Models of a provider with a key move up in the picker, and the
    /// picked one stays picked.
    pub fn checked(&mut self, rows: Vec<(String, String, &'static str, String)>) {
        let picked = (self.screen == Screen::Models && self.tab == 1)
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

    /// Closes the key entry form and drops what was typed in it.
    pub fn close_login(&mut self) {
        self.login_input.clear();
        self.login_editing = false;
    }

    /// The same when the user leaves the page, so no session waits for the key any more.
    pub(crate) fn forget_typed_key(&mut self) {
        self.close_login();
        self.key_awaited = false;
    }

    /// Asks for the key a session needs. Whoever is busy elsewhere finds the reason in the session instead.
    pub fn needs_key(&mut self, session_id: String, provider: &str, message: String) {
        let place = self.providers().iter().position(|(name, _)| name == provider);
        match place {
            Some(place) if self.view.id == session_id && self.screen == Screen::Session => {
                self.open_screen(Screen::Login);
                self.selected = place;
                self.close_login();
                self.login_editing = true;
                self.key_awaited = true;
                self.look_for_keys();
                self.toast = None;
                // Sending began a turn, and there will be none.
                self.view.member_state = MemberState::Idle;
            }
            _ => {
                let id = session_id.clone();
                self.apply_event(Event::SessionError {
                    session_id,
                    message,
                    retryable: false,
                });
                if let Some(view) = self.session_mut(&id) {
                    view.key_error = true;
                }
            }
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
        self.open_screen(Screen::Models);
        self.tab = 0;
        self.selected = 0;
        self.query.clear();
        self.look_for_keys();
        true
    }
}

/// The entries of these providers whose name has every word of `query` in it, provider by provider. There are
/// thousands, so call it once a frame.
pub fn matching<'a>(catalog: &'a Catalog, query: &str, providers: &[String]) -> Vec<&'a ModelEntry> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let fits = |entry: &&ModelEntry| {
        words.is_empty() || {
            let name = format!("{}/{} {}", entry.provider, entry.id, entry.label).to_lowercase();
            words.iter().all(|word| name.contains(word))
        }
    };
    let place = |entry: &ModelEntry| providers.iter().position(|name| *name == entry.provider);
    let mut found: Vec<&ModelEntry> = catalog
        .entries
        .values()
        .filter(|entry| place(entry).is_some())
        .collect();
    found.retain(fits);
    found.sort_by_key(|entry| place(entry));
    found
}
