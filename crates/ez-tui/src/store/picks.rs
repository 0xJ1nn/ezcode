//! What there is to pick from in setup and in the model picker: providers first, then the models of one.

use ez_models::Catalog;
use ez_protocol::ModelId;

use crate::store::connect::provider_label;
use crate::store::models::ANSWERING;
use crate::store::setup::Step;
use crate::store::{AppState, Screen, UiAction};

/// The providers most people have a key for, and what each is known for.
const POPULAR: [(&str, &str); 5] = [
    ("anthropic", "Claude"),
    ("openai", "GPT"),
    ("google", "Gemini"),
    ("openrouter", "every maker, one key"),
    ("deepseek", ""),
];

/// How far into the lists the user is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pick {
    /// The provider whose models are listed.
    pub provider: Option<String>,
    /// The step setup is at, also while another page is over it.
    pub step: Step,
    /// Whether setup lists every provider.
    pub all: bool,
    /// The first line on screen, so the list only moves when the picked row would leave it.
    pub top: usize,
    /// Whether the user moved, so the picked row is their choice and not only the first.
    pub moved: bool,
    /// Whether the picker sent the user to connect a provider, and waits for them to be back.
    pub connecting: bool,
}

/// One line of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Line {
    /// Nothing, between two parts.
    Gap,
    /// The name of a part.
    Head(String),
    /// Something to pick.
    Row(PickRow),
}

/// Something to pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PickRow {
    /// A provider, by name.
    Provider(String),
    /// A server with a name and an address of its own.
    NewServer,
    /// The list of every provider.
    All,
    /// A model of the list.
    Model(ModelId),
    /// A model that is not in the list, by the name that was typed.
    Written(ModelId),
}

/// Which of the lists is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    SetupProvider,
    SetupModel,
    Picker,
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
        Line::Gap | Line::Head(_) => None,
    })
}

impl AppState {
    fn pick_place(&self) -> Option<Place> {
        if self.screen == Screen::Models {
            return Some(Place::Picker);
        }
        if self.screen != Screen::Onboarding {
            return None;
        }
        match Step::at(self.tab) {
            Step::Provider => Some(Place::SetupProvider),
            Step::Model => Some(Place::SetupModel),
            Step::Look | Step::Permissions | Step::Ready => None,
        }
    }

    /// The list on screen, line by line.
    pub(crate) fn pick_lines(&self) -> Vec<Line> {
        let searching = !self.query.trim().is_empty();
        match (self.pick_place(), &self.pick.provider) {
            (None, _) | (Some(Place::SetupModel), None) => Vec::new(),
            (Some(Place::SetupProvider), _) if searching || self.pick.all => self.every_provider(),
            (Some(Place::SetupProvider), _) => self.setup_providers(),
            (Some(Place::SetupModel | Place::Picker), Some(provider)) => self.models_listed(provider),
            (Some(Place::Picker), None) if searching => self.models_searched(),
            (Some(Place::Picker), None) => self.picker_providers(),
        }
    }

    /// The row that is picked.
    pub(crate) fn picked_row(&self) -> Option<PickRow> {
        let lines = self.pick_lines();
        let last = rows(&lines).count().checked_sub(1)?;
        rows(&lines).nth(self.selected.min(last)).cloned()
    }

    /// Picks what the list opens with: the name that was typed, the model in use, or the first row.
    pub(crate) fn pick_first(&mut self) {
        self.pick.moved = false;
        self.pick.top = 0;
        let written = self.query.trim().to_lowercase();
        let lines = self.pick_lines();
        let place = rows(&lines).position(|row| match row {
            PickRow::Model(model) if written.is_empty() => *model == self.view.model,
            PickRow::Model(model) => {
                let id = model.id.to_lowercase();
                id == written || format!("{}/{id}", model.provider.to_lowercase()) == written
            }
            PickRow::Provider(_) | PickRow::NewServer | PickRow::All | PickRow::Written(_) => false,
        });
        self.selected = place.unwrap_or(0);
    }

    /// Lists the models of one provider.
    pub(crate) fn pick_models_of(&mut self, provider: &str) {
        self.pick.provider = Some(provider.to_owned());
        self.query.clear();
        self.pick_first();
    }

    /// Goes one step back inside the lists: out of a search, then out of the longer or deeper list. False when
    /// there is no such step.
    pub(crate) fn pick_back(&mut self) -> bool {
        let Some(place) = self.pick_place() else {
            return false;
        };
        if !self.query.is_empty() {
            self.query.clear();
            self.pick_first();
            return true;
        }
        if place == Place::SetupProvider && self.pick.all {
            self.pick.all = false;
            self.pick_first();
            return true;
        }
        if place != Place::Picker {
            return false;
        }
        let Some(provider) = self.pick.provider.take() else {
            return false;
        };
        self.pick_provider(&provider);
        true
    }

    /// Picks the row of a provider.
    pub(crate) fn pick_provider(&mut self, provider: &str) {
        let lines = self.pick_lines();
        let is_it = |row: &PickRow| matches!(row, PickRow::Provider(name) if name == provider);
        self.selected = rows(&lines).position(is_it).unwrap_or(0);
        self.pick.top = 0;
        self.pick.moved = true;
    }

    /// Changes what the lists are made of. What the user picked stays picked, wherever it is afterwards.
    fn keep_pick(&mut self, change: impl FnOnce(&mut Self)) {
        let picked = self.pick.moved.then(|| self.picked_row()).flatten();
        let to_login = (self.screen == Screen::Login)
            .then(|| self.provider_rows().get(self.selected).cloned())
            .flatten();
        change(self);
        if let Some(place) = to_login.and_then(|picked| self.provider_rows().iter().position(|row| *row == picked)) {
            self.selected = place;
        }
        if self.pick_place().is_none() {
            return;
        }
        let lines = self.pick_lines();
        match picked.and_then(|picked| rows(&lines).position(|row| *row == picked)) {
            Some(place) => self.selected = place,
            None => self.pick_first(),
        }
    }

    /// Takes the newest list of models.
    pub fn take_catalog(&mut self, catalog: Catalog) {
        let is_longer = catalog.providers.len() > self.catalog.providers.len();
        self.keep_pick(|state| {
            state.catalog = catalog;
            state.keep_own_model();
        });
        let looks_for_keys = matches!(self.screen, Screen::Onboarding | Screen::Models | Screen::Login);
        if is_longer && looks_for_keys {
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

    /// The popular providers without a key, after the one in use when that is missing its key.
    fn not_connected(&self, connected: &[String]) -> Vec<Line> {
        let in_use = Some(self.view.model.provider.as_str()).filter(|name| !name.is_empty());
        let popular = POPULAR.iter().map(|(name, _)| *name);
        let names = in_use.into_iter().chain(popular.filter(|name| Some(*name) != in_use));
        names
            .filter(|name| !connected.iter().any(|known| known == name))
            .map(|name| Line::Row(PickRow::Provider(name.to_owned())))
            .collect()
    }

    fn setup_providers(&self) -> Vec<Line> {
        let connected = self.connected();
        let mut lines = Vec::new();
        if !connected.is_empty() {
            lines.push(Line::Head("ready on this computer".to_owned()));
        }
        let missing = self.not_connected(&connected);
        lines.extend(connected.into_iter().map(|name| Line::Row(PickRow::Provider(name))));
        for (title, part) in [
            ("add a key", missing),
            ("or", vec![Line::Row(PickRow::NewServer), Line::Row(PickRow::All)]),
        ] {
            if part.is_empty() {
                continue;
            }
            if !lines.is_empty() {
                lines.push(Line::Gap);
            }
            lines.push(Line::Head(title.to_owned()));
            lines.extend(part);
        }
        lines
    }

    fn picker_providers(&self) -> Vec<Line> {
        let connected = self.connected();
        let missing = self.not_connected(&connected);
        let mut lines: Vec<Line> = connected
            .into_iter()
            .map(|name| Line::Row(PickRow::Provider(name)))
            .collect();
        if !lines.is_empty() {
            lines.push(Line::Gap);
        }
        lines.push(Line::Head("not connected".to_owned()));
        lines.extend(missing);
        lines.extend([Line::Row(PickRow::NewServer), Line::Row(PickRow::All)]);
        lines
    }
}
