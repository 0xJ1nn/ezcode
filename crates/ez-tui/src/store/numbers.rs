//! The numbers of a session. One that is not known is `None`, never a guess.

use ez_protocol::TokenUsage;

use crate::store::{AppState, SessionView};

impl AppState {
    /// How many tokens the model on screen can hold.
    pub fn context_window(&self) -> Option<u64> {
        self.window_of(&self.view)
    }

    /// How full the context is, from 0 to 1. Unknown before the first reply and for an unknown model.
    pub fn context_share(&self) -> Option<f64> {
        self.share_of(&self.view)
    }

    fn window_of(&self, view: &SessionView) -> Option<u64> {
        let specified = self
            .provider_configs
            .get(&view.model.provider)
            .and_then(|provider| provider.models.get(&view.model.id))
            .and_then(|model| model.context_window)
            .filter(|window| *window > 0);
        let own = self
            .own_model
            .as_ref()
            .filter(|entry| entry.model_id() == view.model && entry.context_window > 0)
            .map(|entry| entry.context_window);
        let size = specified
            .or(own)
            .or_else(|| self.catalog.get(&view.model).map(|entry| entry.context_window))?;
        (size > 0).then_some(size)
    }

    /// The same for any open session.
    pub fn share_of(&self, view: &SessionView) -> Option<f64> {
        let window = self.window_of(view)?;
        let used = Some(view.context_tokens).filter(|used| *used > 0)?;
        Some((used as f64 / window as f64).min(1.0))
    }
}

impl SessionView {
    /// Adds what a reply cost. `price` is unknown for a model without a listed one.
    pub(super) fn count(&mut self, usage: TokenUsage, price: Option<f64>) {
        self.usage.input_tokens = self.usage.input_tokens.saturating_add(usage.input_tokens);
        self.usage.output_tokens = self.usage.output_tokens.saturating_add(usage.output_tokens);
        self.usage.cache_read_tokens = self.usage.cache_read_tokens.saturating_add(usage.cache_read_tokens);
        self.usage.cache_write_tokens = self.usage.cache_write_tokens.saturating_add(usage.cache_write_tokens);
        self.context_tokens = usage.input_tokens + usage.cache_read_tokens + usage.output_tokens;
        match price {
            Some(cost) => self.cost_usd += cost,
            None => {
                self.unpriced = true;
                self.turn_unpriced = true;
            }
        }
    }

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
