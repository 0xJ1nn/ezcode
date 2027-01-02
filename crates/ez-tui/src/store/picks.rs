//! What there is to pick from in the model list: the models of every connected provider, then every other provider.

use ez_models::{is_builtin_provider, local_address};
use ez_protocol::{ModelId, ModelList, UiAction};

use crate::store::connect::{ConnectField, provider_label};
use crate::store::models::ANSWERING;
use crate::store::{AppState, Screen};

/// The providers most people have a key for, and what each is known for.
const POPULAR: [(&str, &str); 5] = [
    ("anthropic", "Claude"),
    ("openai", "GPT"),
    ("google", "Gemini"),
    ("openrouter", "every maker, one key"),
    ("deepseek", ""),
];

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Line {
    /// Nothing, between two parts.
    Gap,
    /// The name of a part.
    Head(String),
    /// A connected provider, over its models.
    Models(String),
    /// Something to pick.
    Row(PickRow),
    /// A field of the form for the provider above it.
    Field(ConnectField),
    /// What is known about the key that is typed, in two lines.
    About(usize),
}

/// Something to pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PickRow {
    /// A model of the list.
    Model(ModelId),
    /// A model that is not in the list, by the name that was typed.
    Written(ModelId),
    /// A connected provider that lists no models, so their names have to be typed.
    NoModels(String),
    /// A provider that takes a key, by name.
    Provider(String),
    /// A server with a name and an address of its own.
    NewServer,
}

/// What a popular provider is known for.
pub(crate) fn known_for(provider: &str) -> &'static str {
    let known = POPULAR.iter().find(|(name, _)| *name == provider);
    known.map_or("", |(_, note)| note)
}

/// The rows among the lines.
pub(crate) fn rows(lines: &[Line]) -> impl Iterator<Item = &PickRow> {
    lines.iter().filter_map(|line| match line {
        Line::Row(row) => Some(row),
        Line::Gap | Line::Head(_) | Line::Models(_) | Line::Field(_) | Line::About(_) => None,
    })
}

impl AppState {
    /// The list, line by line: the models that can be used, then the providers a key can be added for. The form
    /// of a provider stands under its row.
    pub(crate) fn pick_lines(&self) -> Vec<Line> {
        let connected = self.connected();
        let mut lines = self.models_lines(&connected);
        let mut part = |title: String, rows: Vec<PickRow>| {
            if rows.is_empty() {
                return;
            }
            if !lines.is_empty() {
                lines.push(Line::Gap);
            }
            lines.push(Line::Head(title));
            for row in rows {
                let form = self.connect.as_ref().filter(|form| match &row {
                    PickRow::Provider(name) => form.provider.as_ref() == Some(name),
                    PickRow::NewServer => form.provider.is_none(),
                    PickRow::Model(_) | PickRow::Written(_) | PickRow::NoModels(_) => false,
                });
                lines.push(Line::Row(row));
                if let Some(form) = form {
                    lines.extend(form.fields().into_iter().map(Line::Field));
                    lines.extend([Line::About(0), Line::About(1)]);
                }
            }
        };
        let (popular, others) = self.not_connected(&connected);
        part("not connected".to_owned(), popular);
        part(format!("every other provider  {}", others.len()), others);
        let keyed = connected.iter().filter(|name| !self.takes_no_key(name));
        let keyed = keyed.filter(|name| self.is_provider_searched(name));
        part(
            "change a key".to_owned(),
            keyed.cloned().map(PickRow::Provider).collect(),
        );
        self.add_written(&connected, &mut lines);
        lines
    }

    /// The row that is picked.
    pub(crate) fn picked_row(&self) -> Option<PickRow> {
        let lines = self.pick_lines();
        let last = rows(&lines).count().checked_sub(1)?;
        rows(&lines).nth(self.selected.min(last)).cloned()
    }

    /// Picks what the list opens with: the name that was typed, the model in use, or the first row.
    pub(crate) fn pick_first(&mut self) {
        self.pick_moved = false;
        self.page_scroll = 0;
        let written = self.query.trim().to_lowercase();
        let lines = self.pick_lines();
        let place = rows(&lines).position(|row| match row {
            PickRow::Model(model) if written.is_empty() => *model == self.view.model,
            PickRow::Model(model) => {
                let id = model.id.to_lowercase();
                id == written || format!("{}/{id}", model.provider.to_lowercase()) == written
            }
            PickRow::Provider(_) | PickRow::NewServer | PickRow::Written(_) | PickRow::NoModels(_) => false,
        });
        self.selected = place.unwrap_or(0);
    }

    /// Picks the first model of a provider, or the provider itself where it is not connected.
    pub(crate) fn pick_provider(&mut self, provider: &str) {
        let lines = self.pick_lines();
        let is_model = |row: &PickRow| match row {
            PickRow::Model(model) => model.provider == provider,
            PickRow::NoModels(name) => name == provider,
            PickRow::Written(_) | PickRow::Provider(_) | PickRow::NewServer => false,
        };
        self.selected = rows(&lines)
            .position(is_model)
            .or_else(|| rows(&lines).position(|row| *row == PickRow::Provider(provider.to_owned())))
            .unwrap_or(0);
        self.pick_moved = true;
    }

    /// Picks the row at which a key is added or changed.
    pub(crate) fn pick_key_of(&mut self, provider: Option<&str>) {
        let lines = self.pick_lines();
        let is_it = |row: &PickRow| match row {
            PickRow::Provider(name) => provider.is_none_or(|provider| provider == name),
            PickRow::NewServer | PickRow::Model(_) | PickRow::Written(_) | PickRow::NoModels(_) => false,
        };
        self.selected = rows(&lines).position(is_it).unwrap_or(0);
        self.pick_moved = true;
    }

    /// Goes on to the first row of the next part, after the last to the first.
    pub(crate) fn pick_next_part(&mut self) {
        let lines = self.pick_lines();
        let (mut row, mut first, mut starts) = (0, true, Vec::new());
        for line in &lines {
            match line {
                Line::Head(_) | Line::Models(_) => first = true,
                Line::Row(_) => {
                    if std::mem::take(&mut first) {
                        starts.push(row);
                    }
                    row += 1;
                }
                Line::Gap | Line::Field(_) | Line::About(_) => {}
            }
        }
        let next = starts.iter().find(|start| **start > self.selected);
        self.selected = next.or(starts.first()).copied().unwrap_or(0);
        self.pick_moved = true;
    }

    /// Changes what the list is made of. What the user picked stays picked, wherever it is afterwards.
    fn keep_pick(&mut self, change: impl FnOnce(&mut Self)) {
        if self.screen != Screen::Models {
            change(self);
            return;
        }
        let picked = self.pick_moved.then(|| self.picked_row()).flatten();
        change(self);
        let lines = self.pick_lines();
        let place = picked
            .as_ref()
            .and_then(|picked| rows(&lines).position(|row| row == picked));
        match (place, picked) {
            (Some(place), _) => self.selected = place,
            // Its models are known by now.
            (None, Some(PickRow::NoModels(provider))) => self.pick_provider(&provider),
            (None, _) => self.pick_first(),
        }
    }

    /// Takes the newest list of models.
    pub fn take_models(&mut self, list: ModelList) {
        let is_longer = list.providers.len() > self.catalog.providers.len();
        self.keep_pick(|state| {
            state.catalog = list;
            state.keep_own_model();
        });
        if is_longer && matches!(self.screen, Screen::Onboarding | Screen::Models) {
            // The list names the variables of its providers, so their keys can only be found now.
            self.push_action(UiAction::RerunDoctor);
        }
    }

    /// Takes what a check of the setup found.
    pub fn checked(&mut self, found: Vec<(String, String, &'static str, String)>) {
        self.keep_pick(|state| state.doctor_rows = found);
    }

    /// How a provider is called where people pick one.
    pub(crate) fn provider_title(&self, provider: &str) -> String {
        let listed = self.catalog.provider(provider).map(|entry| entry.name.trim());
        let title = listed.filter(|name| !name.is_empty());
        title.unwrap_or_else(|| provider_label(provider)).to_owned()
    }

    /// The providers that can answer: they have a key, or need none and are there. The one in use comes first and
    /// those on this computer last.
    pub(crate) fn connected(&self) -> Vec<String> {
        let in_use = self.view.model.provider.as_str();
        let checks = || self.doctor_rows.iter().filter(|(group, ..)| group == "models");
        let passed = checks().filter(|(_, _, status, _)| *status == "pass");
        let mut names: Vec<String> = passed.map(|(_, name, ..)| name.clone()).collect();
        // Until the check is through, the one in use has the benefit of the doubt.
        if !in_use.is_empty() && !checks().any(|(_, name, ..)| name == in_use) {
            names.push(in_use.to_owned());
        }
        names.sort_by_key(|name| {
            let title = self.provider_title(name).to_lowercase();
            (name != in_use, self.takes_no_key(name), title)
        });
        names
    }

    /// What a provider that is ready answers with: a key and where that is, or none at all.
    pub(crate) fn connected_how(&self, provider: &str) -> Option<String> {
        let found = self.connected().contains(&provider.to_owned());
        let mut checks = self.doctor_rows.iter().filter(|(group, ..)| group == "models");
        let detail = checks.find(|(_, name, ..)| name == provider).map(|(.., detail)| detail);
        found.then(|| match detail.map(String::as_str) {
            Some(ANSWERING) => "running, no key needed".to_owned(),
            Some(found) if found.starts_with("key found") => found.to_owned(),
            Some(_) => "key saved".to_owned(),
            None => "in use".to_owned(),
        })
    }

    /// Where a provider tells how to get a key.
    pub(crate) fn docs_of(&self, provider: &str) -> Option<String> {
        self.catalog.provider(provider)?.docs.clone()
    }

    /// The providers without a key that fit what is typed: the one in use and the popular ones, with a server of
    /// one's own, then all others by name.
    fn not_connected(&self, connected: &[String]) -> (Vec<PickRow>, Vec<PickRow>) {
        let in_use = Some(self.view.model.provider.as_str()).filter(|name| !name.is_empty());
        let popular = POPULAR.iter().map(|(name, _)| *name);
        let first: Vec<&str> = in_use
            .into_iter()
            .chain(popular.filter(|name| Some(*name) != in_use))
            .collect();
        let is_free = |name: &str| !connected.iter().any(|known| known == name) && self.is_provider_searched(name);
        let mut near: Vec<PickRow> = first
            .iter()
            .filter(|name| is_free(name))
            .map(|name| PickRow::Provider((*name).to_owned()))
            .collect();
        if self.is_searched("another server") {
            near.push(PickRow::NewServer);
        }
        let mut others = self.offered();
        let has_models_or_local = |name: &str| {
            !self.catalog.is_listed
                || self.catalog.models_of(name).next().is_some()
                || local_address(name).is_some()
                || self.provider_configs.contains_key(name)
                || self.start.1.provider == name
                || self.own_model.as_ref().is_some_and(|own| own.provider == name)
        };
        // Google goes by two names, and stands in the list under the first.
        others.retain(|name| {
            name != "gemini" && !first.contains(&name.as_str()) && is_free(name) && has_models_or_local(name)
        });
        others.sort_by_key(|name| (!is_builtin_provider(name), self.provider_title(name).to_lowercase()));
        (near, others.into_iter().map(PickRow::Provider).collect())
    }

    fn is_provider_searched(&self, name: &str) -> bool {
        self.is_searched(&format!("{} {name} {}", self.provider_title(name), known_for(name)))
    }
}
