//! The parts of the lists in setup and the model picker that follow what is typed.

use ez_models::ModelEntry;
use ez_protocol::ModelId;

use crate::store::AppState;
use crate::store::picks::{Line, PickRow, rows};

impl AppState {
    /// Every provider that fits what is typed, by name.
    pub(super) fn every_provider(&self) -> Vec<Line> {
        let mut found: Vec<(String, String)> = self
            .offered()
            .into_iter()
            .map(|name| (self.provider_title(&name), name))
            .filter(|(title, name)| self.is_searched(&format!("{title} {name}")))
            .collect();
        found.sort_by_key(|(title, _)| title.to_lowercase());
        let providers = found.into_iter().map(|(_, name)| PickRow::Provider(name));
        providers.chain([PickRow::NewServer]).map(Line::Row).collect()
    }

    /// The models of one provider that fit what is typed, the newest first.
    pub(super) fn models_listed(&self, provider: &str) -> Vec<Line> {
        let mut found = self.models_fitting(provider);
        found.sort_by(|a, b| b.released.cmp(&a.released).then_with(|| a.label.cmp(&b.label)));
        let mut lines: Vec<Line> = found
            .iter()
            .map(|entry| Line::Row(PickRow::Model(entry.model_id())))
            .collect();
        let written = self.query.trim();
        if lines.is_empty() && !written.is_empty() && !written.contains(char::is_whitespace) {
            lines.push(Line::Row(PickRow::Written(ModelId {
                provider: provider.to_owned(),
                id: written.to_owned(),
            })));
        }
        lines
    }

    /// The models of all connected providers that fit what is typed, under the name of each.
    pub(super) fn models_searched(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut part = |title: String, part: Vec<PickRow>| {
            if part.is_empty() {
                return;
            }
            if !lines.is_empty() {
                lines.push(Line::Gap);
            }
            lines.push(Line::Head(title));
            lines.extend(part.into_iter().map(Line::Row));
        };
        for provider in self.connected() {
            let found = self.models_fitting(&provider);
            let found = found.iter().map(|entry| PickRow::Model(entry.model_id())).collect();
            part(self.provider_title(&provider), found);
        }
        if let Some(written) = self.model_written() {
            let row = if self.catalog.get(&written).is_some() {
                PickRow::Model(written)
            } else {
                PickRow::Written(written)
            };
            let listed = rows(&lines).any(|known| *known == row);
            if !listed {
                let title = match &row {
                    PickRow::Model(model) | PickRow::Written(model) => self.provider_title(&model.provider),
                    PickRow::Provider(_) | PickRow::NewServer | PickRow::All => String::new(),
                };
                if !lines.is_empty() {
                    lines.push(Line::Gap);
                }
                lines.extend([Line::Head(title), Line::Row(row)]);
            }
        }
        lines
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
    fn is_searched(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        let query = self.query.to_lowercase();
        query.split_whitespace().all(|word| text.contains(word))
    }
}
