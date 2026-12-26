//! Connecting a provider: its address, its key, and how it is listed.

use ez_core::ProviderConfig;
use ez_models::{KeyCheck, local_address};

use crate::store::{AppState, Screen};

/// One field of the connect form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectField {
    /// Name of a new server.
    Name,
    /// Address the server answers at.
    Address,
    /// Key kept in the keychain; may be empty.
    Key,
}

/// What is known about the key that is typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum KeyState {
    /// Nobody has asked.
    #[default]
    Typed,
    /// The provider is being asked.
    Asked {
        /// Whether the key is saved as soon as the provider takes it.
        then_save: bool,
    },
    /// What the provider said.
    Said(KeyCheck),
}

/// A provider being connected, or given an address and a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectForm {
    /// The existing provider, or `None` while adding another server.
    pub provider: Option<String>,
    /// The field being typed in.
    pub field: ConnectField,
    /// Name of another server, while it is not saved yet.
    pub name: String,
    /// Address typed for the server.
    pub address: String,
    /// Whether this provider needs an address before its key.
    pub needs_address: bool,
    /// Why the field last entered was refused.
    pub error: Option<String>,
    /// What is known about the typed key.
    pub key: KeyState,
    /// The number of the last check of its key, so an answer about another key is told from it.
    pub check: u64,
}

impl ConnectForm {
    /// Whether there is no field before this one to go back to.
    pub(crate) fn is_at_first_field(&self) -> bool {
        match self.field {
            ConnectField::Name => true,
            ConnectField::Address => self.provider.is_some(),
            ConnectField::Key => !self.needs_address,
        }
    }

    /// A form for another server: name, address, then key.
    pub(crate) fn new_server() -> Self {
        Self {
            provider: None,
            field: ConnectField::Name,
            name: String::new(),
            address: String::new(),
            needs_address: true,
            error: None,
            key: KeyState::Typed,
            check: 0,
        }
    }

    /// A form that starts at the address of a provider ez does not know.
    pub(crate) fn address_for(name: String) -> Self {
        Self {
            provider: Some(name),
            field: ConnectField::Address,
            name: String::new(),
            address: String::new(),
            needs_address: true,
            error: None,
            key: KeyState::Typed,
            check: 0,
        }
    }

    /// A form that starts at the key of a provider whose address is known.
    pub(crate) fn key_for(name: String) -> Self {
        Self {
            provider: Some(name),
            field: ConnectField::Key,
            name: String::new(),
            address: String::new(),
            needs_address: false,
            error: None,
            key: KeyState::Typed,
            check: 0,
        }
    }

    /// The fields shown in order for this form.
    pub fn fields(&self) -> Vec<ConnectField> {
        let mut fields = Vec::new();
        if self.provider.is_none() {
            fields.push(ConnectField::Name);
        }
        if self.needs_address {
            fields.push(ConnectField::Address);
        }
        fields.push(ConnectField::Key);
        fields
    }

    /// The name this form saves under.
    pub fn provider_name(&self) -> String {
        self.provider.clone().unwrap_or_else(|| self.name.trim().to_owned())
    }
}

/// What the connect form saved when it finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConnectOutcome {
    /// Only an address, with the key left empty.
    AddressOnly,
    /// An address and a key.
    KeySaved,
}

/// One row of the provider list of the login screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProviderRow {
    /// Add a server with its own name and address.
    NewServer,
    /// An existing provider, by name.
    Provider(String),
}

/// How a provider is called on screen.
pub fn provider_label(name: &str) -> &str {
    if name == "lmstudio" { "lm studio" } else { name }
}

impl AppState {
    /// Where this provider sends its requests, when that is known.
    pub fn provider_address(&self, name: &str) -> Option<String> {
        let filled = |value: &str| !value.trim().is_empty();
        let own = self
            .provider_configs
            .get(name)
            .and_then(|entry| entry.base_url.as_deref())
            .filter(|address| filled(address));
        if let Some(address) = own {
            return Some(address.trim().to_owned());
        }
        if let Some(address) = local_address(name) {
            return Some(address.to_owned());
        }
        // The same place under a name of its own, for the other API format.
        let listed = if name == "openai-responses" { "openai" } else { name };
        self.catalog
            .provider(listed)
            .and_then(|entry| entry.address.as_deref())
            .filter(|address| filled(address))
            .map(|address| address.trim().to_owned())
    }

    /// Whether this provider is a server on this computer or the local network.
    pub fn provider_is_local(&self, name: &str) -> bool {
        self.provider_address(name).as_deref().is_some_and(ez_models::is_here)
    }

    /// Whether this is a local model runner, which asks for no key. Any other server nearby can want one.
    pub(crate) fn takes_no_key(&self, name: &str) -> bool {
        ez_models::local_address(name).is_some() && self.provider_is_local(name) && self.has_key(name) != Some(true)
    }

    /// The word at the right of a provider row, when there is one.
    pub fn provider_status(&self, name: &str) -> Option<&'static str> {
        if self.has_key(name) == Some(true) {
            Some("key saved")
        } else if self.takes_no_key(name) {
            Some("no key needed")
        } else {
            None
        }
    }

    /// The rows of the provider list that fit the search field.
    pub(crate) fn provider_rows(&self) -> Vec<ProviderRow> {
        let query = self.query.trim().to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let mut rows = vec![ProviderRow::NewServer];
        for (name, _) in self.providers() {
            let text = format!("{} {}", name, provider_label(&name)).to_lowercase();
            if words.iter().all(|word| text.contains(word)) {
                rows.push(ProviderRow::Provider(name));
            }
        }
        rows
    }

    /// Picks the first provider that fits what is written, or the first row when nothing is written.
    pub(crate) fn pick_provider_row(&mut self) {
        if self.query.trim().is_empty() {
            self.selected = 0;
            return;
        }
        let rows = self.provider_rows();
        let found = rows
            .iter()
            .position(|row| matches!(row, ProviderRow::Provider(_)))
            .unwrap_or(0);
        self.selected = found;
    }

    /// Opens the form for another server with its own name and address.
    pub(crate) fn open_new_server(&mut self) {
        self.close_login();
        self.connect = Some(ConnectForm::new_server());
    }

    /// Opens the form for a provider, asking for its address first when it has none.
    pub(crate) fn open_provider_form(&mut self, name: &str) {
        let form = if self.provider_address(name).is_some() {
            ConnectForm::key_for(name.to_owned())
        } else {
            ConnectForm::address_for(name.to_owned())
        };
        self.close_login();
        self.connect = Some(form);
    }

    /// Closes the key entry form and drops what was typed in it.
    pub fn close_login(&mut self) {
        self.login_input.clear();
        self.connect = None;
    }

    /// The same when the user leaves the page, so no session waits for the key any more.
    pub(crate) fn forget_typed_key(&mut self) {
        self.close_login();
        self.key_awaited = false;
    }

    /// Records an address that was just saved into the user's config.
    pub(crate) fn save_provider_address(&mut self, provider: &str, address: &str) {
        let entry = self.provider_configs.entry(provider.to_owned()).or_default();
        *entry = ProviderConfig {
            base_url: Some(address.to_owned()),
            ..entry.clone()
        };
        self.push_action(crate::store::UiAction::Save(vec![ez_core::Setting::ProviderBaseUrl {
            provider: provider.to_owned(),
            base_url: address.to_owned(),
        }]));
    }

    /// Leaves the connect form after its fields are done.
    pub(crate) fn finish_connect(&mut self, provider: &str, outcome: ConnectOutcome) {
        let awaited = std::mem::take(&mut self.key_awaited);
        let setup = self.screen == Screen::Onboarding;
        self.close_login();
        if outcome == ConnectOutcome::KeySaved {
            // Counts as connected from now on. The check that follows the saving corrects it when that failed.
            self.doctor_rows
                .retain(|(group, name, ..)| group != "models" || name != provider);
            let row = (
                "models".to_owned(),
                provider.to_owned(),
                "pass",
                "configured".to_owned(),
            );
            self.doctor_rows.push(row);
        }
        if awaited {
            self.open_screen(Screen::Session);
            return;
        }
        if setup {
            self.open_setup_model(provider);
            return;
        }
        if self.back.last() == Some(&Screen::Models) {
            // Connected from the picker, so its models are what comes next.
            self.go_back();
            self.pick_models_of(provider);
        }
        let (word, hint) = match outcome {
            ConnectOutcome::KeySaved => (format!("saving {provider} key"), "OS keychain"),
            ConnectOutcome::AddressOnly => (format!("saved {provider}"), "config.jsonc"),
        };
        self.toast = Some((word, Some(hint.to_owned()), false));
    }
}
