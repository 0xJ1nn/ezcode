//! Which models and providers there are to pick from.

use ez_models::{Catalog, ModelEntry, local_address};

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
        matching(&self.catalog, &self.query)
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
        self.screen = Screen::Models;
        self.tab = 0;
        self.selected = 0;
        self.query.clear();
        true
    }
}

/// The entries whose name has every word of `query` in it. There are thousands, so call it once a frame.
pub fn matching<'a>(catalog: &'a Catalog, query: &str) -> Vec<&'a ModelEntry> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let fits = |entry: &&ModelEntry| {
        words.is_empty() || {
            let name = format!("{}/{} {}", entry.provider, entry.id, entry.label).to_lowercase();
            words.iter().all(|word| name.contains(word))
        }
    };
    catalog.entries.values().filter(fits).collect()
}
