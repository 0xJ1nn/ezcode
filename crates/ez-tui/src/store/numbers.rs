//! The numbers of a session. One that is not known is `None`, never a guess.

use crate::store::{AppState, SessionView};

impl AppState {
    /// How many tokens the model on screen can hold.
    pub fn context_window(&self) -> Option<u64> {
        let model = &self.view.model;
        let configured = self.known_window.as_ref().filter(|(known, _)| known == model);
        let size = match configured {
            Some((_, size)) => *size,
            None => self.catalog.get(model)?.context_window,
        };
        (size > 0).then_some(size)
    }

    /// How full the context is, from 0 to 1. Unknown before the first reply and for an unknown model.
    pub fn context_share(&self) -> Option<f64> {
        let window = self.context_window()?;
        let used = Some(self.view.context_tokens).filter(|used| *used > 0)?;
        Some((used as f64 / window as f64).min(1.0))
    }
}

impl SessionView {
    /// How much of what the model read came from the provider's cache, in percent.
    pub fn cache_percent(&self) -> Option<u64> {
        let read = self.usage.input_tokens + self.usage.cache_read_tokens;
        let share = self.usage.cache_read_tokens as f64 / read as f64;
        (read > 0).then(|| (share * 100.0).round() as u64)
    }

    /// What the session cost, when the price of all of it is known.
    pub fn cost(&self) -> Option<f64> {
        (!self.unpriced && self.usage.output_tokens > 0).then_some(self.cost_usd)
    }
}
