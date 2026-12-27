//! The models in the list, as far as they fit what is typed.

use ez_models::ModelEntry;
use ez_protocol::ModelId;

use crate::store::AppState;
use crate::store::picks::{Line, PickRow, rows};

impl AppState {
    /// The models of all connected providers that fit what is typed, under the name of each and the newest first.
    pub(super) fn models_lines(&self, connected: &[String]) -> Vec<Line> {
        let mut lines = Vec::new();
        for provider in connected {
            let is_listed = self.catalog.models_of(provider).next().is_some();
            let mut found = self.models_fitting(provider);
            found.sort_by(|a, b| b.released.cmp(&a.released).then_with(|| a.label.cmp(&b.label)));
            let mut part: Vec<Line> = found
                .iter()
                .map(|entry| Line::Row(PickRow::Model(entry.model_id())))
                .collect();
            if !is_listed && self.query.trim().is_empty() {
                part.push(Line::Row(PickRow::NoModels(provider.clone())));
            }
            push_part(&mut lines, Line::Models(provider.clone()), part);
        }
        if let Some(written) = self.model_written() {
            let row = if self.catalog.get(&written).is_some() {
                PickRow::Model(written.clone())
            } else {
                PickRow::Written(written.clone())
            };
            if !rows(&lines).any(|known| *known == row) {
                push_part(&mut lines, Line::Models(written.provider), vec![Line::Row(row)]);
            }
        }
        lines
    }

    /// What is typed as the name of a model of each connected provider whose models nobody knows.
    pub(super) fn add_written(&self, connected: &[String], lines: &mut Vec<Line>) {
        let written = self.query.trim();
        if written.is_empty() || written.contains(|sign: char| sign == '/' || sign.is_whitespace()) {
            return;
        }
        let unlisted = |name: &&String| self.catalog.models_of(name).next().is_none();
        for provider in connected.iter().filter(unlisted) {
            let model = ModelId {
                provider: provider.clone(),
                id: written.to_owned(),
            };
            let row = Line::Row(PickRow::Written(model));
            push_part(lines, Line::Models(provider.clone()), vec![row]);
        }
    }

    /// The model that is typed as `provider/id`, whether its provider is connected or not.
    fn model_written(&self) -> Option<ModelId> {
        let text = self.query.trim();
        let (provider, id) = text.split_once('/')?;
        let whole = !provider.is_empty() && !id.is_empty() && !id.ends_with('/');
        (whole && !text.contains(char::is_whitespace)).then(|| ModelId {
            provider: provider.to_owned(),
            id: id.to_owned(),
        })
    }

    fn models_fitting(&self, provider: &str) -> Vec<&ModelEntry> {
        let title = self.provider_title(provider);
        let entries = self.catalog.models_of(provider);
        entries
            .filter(|entry| self.is_searched(&format!("{provider}/{} {} {title}", entry.id, entry.label)))
            .collect()
    }

    /// Whether every word that is typed is in this text.
    pub(super) fn is_searched(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        let query = self.query.to_lowercase();
        query.split_whitespace().all(|word| text.contains(word))
    }
}

/// Adds a part under its heading, unless there is nothing in it.
fn push_part(lines: &mut Vec<Line>, head: Line, part: Vec<Line>) {
    if part.is_empty() {
        return;
    }
    if !lines.is_empty() {
        lines.push(Line::Gap);
    }
    lines.push(head);
    lines.extend(part);
}
