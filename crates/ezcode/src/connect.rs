//! Connecting a provider: what is typed, what the provider said about it, and what is saved.

use ez_protocol::{KeyCheck, Setting, UiAction};
use rune::{SecretInput, TextEdit, Tx};

use crate::menu::Menu;
use crate::offers::provider_name;
use crate::over::Over;
use crate::providers::{HERE, Known};
use crate::session::Part;
use crate::window::Window;

/// The sheet with the providers, and the form of the one you picked.
#[derive(Debug, Default)]
pub struct Connect {
    /// What the list is searched for.
    pub search: TextEdit,
    /// Every provider there is.
    pub providers: Vec<Known>,
    /// The form, when a provider is picked.
    pub form: Option<Form>,
    /// Why there is no model to choose, while there is none.
    pub none: NoModels,
    /// How often a provider was asked, so an answer to an earlier question is told from the last.
    asked: u64,
}

/// What a provider needs before it can be used.
#[derive(Debug)]
pub struct Form {
    /// The provider. Another server has none until it is saved.
    pub provider: Option<Known>,
    /// The name of another server.
    pub name: TextEdit,
    /// Where it answers, when ez does not know that.
    pub address: Option<TextEdit>,
    /// Its key.
    pub key: SecretInput,
    said: Said,
    /// What was typed when that was said.
    about: Typed,
}

/// What is known about what is typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// Nobody has asked.
    Nothing,
    /// This has to be written in another way first.
    Wrong(String),
    /// The provider is being asked.
    Asked,
    /// What it answered.
    Heard(KeyCheck),
    /// The key is on its way to the keychain, which can ask for a password.
    Saving,
}

/// Why there is no model to choose.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum NoModels {
    /// The list is on its way.
    #[default]
    Loading,
    /// It could not be loaded, for this reason.
    NotLoaded(String),
    /// This program runs here and has no models yet.
    NoneHere(String),
    /// No provider is connected.
    NoProvider,
}

/// What is typed in a form. The key is only known by how often it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Typed {
    name: String,
    address: Option<String>,
    key: u64,
}

impl Form {
    /// An empty form. It asks for the address when that is not known.
    pub fn new(provider: Option<Known>) -> Self {
        let has_address = provider.as_ref().is_some_and(|provider| provider.address.is_some());
        let (name, key) = (TextEdit::default(), SecretInput::default());
        let address = (!has_address).then(TextEdit::default);
        let about = Typed {
            name: String::new(),
            address: address.as_ref().map(|_| String::new()),
            key: key.revision(),
        };
        Self {
            provider,
            name,
            address,
            key,
            said: Said::Nothing,
            about,
        }
    }

    fn typed(&self) -> Typed {
        Typed {
            name: self.name.text.to_string(),
            address: self.address.as_ref().map(|address| address.text.to_string()),
            key: self.key.revision(),
        }
    }

    /// What is known. An answer about something typed before says nothing about what is typed now.
    pub fn said(&self) -> &Said {
        const NOTHING: &Said = &Said::Nothing;
        if self.about == self.typed() {
            &self.said
        } else {
            NOTHING
        }
    }

    /// Takes in what is known about what is typed now.
    pub fn learn(&mut self, said: Said) {
        self.about = self.typed();
        self.said = said;
    }

    /// The id it is saved under.
    fn id(&self) -> String {
        match &self.provider {
            Some(provider) => provider.id.clone(),
            None => self.name.text.trim().to_owned(),
        }
    }

    fn written_address(&self) -> Option<String> {
        self.address.as_ref().map(|address| address.text.trim().to_owned())
    }

    fn written_key(&self) -> String {
        self.key.expose_secret(|key| key.trim().to_owned())
    }

    /// Whether the provider runs on this computer and asks for no key.
    pub fn keyless(&self) -> bool {
        self.provider
            .as_ref()
            .is_some_and(|provider| HERE.contains(&provider.id.as_str()))
    }

    /// Whether there is enough to ask the provider.
    pub fn is_ready(&self) -> bool {
        if matches!(self.said(), Said::Asked | Said::Saving) {
            return false;
        }
        self.address.is_some() || !self.key.is_empty() || self.keyless()
    }
}

/// The part of an address that says which computer it is.
pub fn host(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.rsplit_once('@').map_or(host, |(_, host)| host)
}

fn check_address(address: &str) -> Result<(), String> {
    let is_web = address.starts_with("http://") || address.starts_with("https://");
    if is_web && !host(address).is_empty() && !address.contains(char::is_whitespace) {
        Ok(())
    } else {
        Err("Write an address like https://host/v1.".to_owned())
    }
}

fn check_name(name: &str) -> Result<(), String> {
    let fits = |letter: char| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_';
    if name.is_empty() {
        Err("Give the server a name.".to_owned())
    } else if !name.chars().all(fits) {
        Err("A name may use letters, digits, - and _ only.".to_owned())
    } else if name.starts_with(['-', '_']) {
        Err("A name starts with a letter or a digit.".to_owned())
    } else {
        Ok(())
    }
}

impl Window {
    /// The name of a provider, as people know it.
    pub(crate) fn name_of(&self, provider: &str) -> String {
        match &self.live {
            Some(live) => provider_name(&live.models, provider),
            None => provider.to_owned(),
        }
    }

    fn is_known(&self, provider: &str) -> bool {
        // ez has a name of its own for the other format of OpenAI.
        provider == "openai-responses"
            || self.live.as_ref().is_some_and(|live| {
                live.models.provider(provider).is_some() || live.config.providers.contains_key(provider)
            })
    }

    /// Whether a provider is being asked, or the models are being loaded, which the signal shows.
    pub(crate) fn waits_for_a_provider(&self) -> bool {
        let form = self
            .connect
            .form
            .as_ref()
            .filter(|_| self.over == Some(Over::Providers));
        form.is_some_and(|form| matches!(form.said(), Said::Asked | Said::Saving))
            || (self.menu == Some(Menu::Model) && self.offers.is_empty() && self.connect.none == NoModels::Loading)
    }

    /// Why there is no model to choose.
    pub(crate) fn why_no_models(&self) -> NoModels {
        let Some(live) = &self.live else {
            return NoModels::NoProvider;
        };
        let empty = |provider: &&String| live.models.models_of(provider).next().is_none();
        let runs_empty = |provider: &&String| HERE.contains(&provider.as_str()) && empty(provider);
        if let Some(provider) = live.usable.iter().find(runs_empty) {
            NoModels::NoneHere(provider_name(&live.models, provider))
        } else if let Some(why) = &live.unlisted {
            NoModels::NotLoaded(why.clone())
        } else if live.connected && live.models.is_listed {
            NoModels::NoProvider
        } else {
            NoModels::Loading
        }
    }

    /// Asks for the models once more.
    pub(crate) fn look_again(&mut self) {
        if let Some(live) = &mut self.live {
            live.unlisted = None;
        }
        self.connect.none = NoModels::Loading;
        self.act(UiAction::RerunDoctor);
    }

    /// Opens the list of providers.
    pub(crate) fn open_providers(&mut self) {
        self.menu = None;
        self.connect.search = TextEdit::default();
        self.connect.providers = self.known_providers();
        self.connect.form = None;
        self.over = Some(Over::Providers);
    }

    /// Opens the form of a provider, or the one for another server.
    pub(crate) fn connect_to(&mut self, provider: Option<&str>) {
        self.menu = None;
        self.connect.form = Some(Form::new(provider.map(|provider| self.known(provider))));
        self.over = Some(Over::Providers);
    }

    /// Asks the provider about what is typed, or saves it once the answer is there.
    pub(crate) fn send_form(&mut self, tx: &mut Tx) {
        let Some(form) = self.connect.form.as_ref().filter(|form| form.is_ready()) else {
            return;
        };
        if form.keyless() && form.written_key().is_empty() {
            return self.save_form(tx);
        }
        match form.said() {
            Said::Heard(KeyCheck::Works | KeyCheck::Open | KeyCheck::Unknown(_)) => self.save_form(tx),
            Said::Nothing | Said::Wrong(_) | Said::Heard(KeyCheck::Refused(_)) => self.ask_about_form(),
            Said::Asked | Said::Saving => {}
        }
    }

    fn ask_about_form(&mut self) {
        let Some(form) = &self.connect.form else { return };
        let (provider, address, key) = (form.id(), form.written_address(), form.written_key());
        let named = match &form.provider {
            Some(_) => Ok(()),
            None if self.is_known(&provider) => Err(format!("{provider} is there already.")),
            None => check_name(&provider),
        };
        let right = named.and_then(|()| address.as_deref().map_or(Ok(()), check_address));
        self.connect.asked += 1;
        let number = self.connect.asked;
        let Some(form) = &mut self.connect.form else { return };
        if let Err(words) = right {
            return form.learn(Said::Wrong(words));
        }
        form.learn(Said::Asked);
        self.act(UiAction::CheckKey {
            number,
            provider,
            address,
            key,
        });
    }

    /// Takes what a provider said, unless something else was asked since.
    pub(crate) fn key_checked(&mut self, number: u64, said: KeyCheck) {
        let is_last = number == self.connect.asked;
        if let Some(form) = self.connect.form.as_mut().filter(|_| is_last)
            && *form.said() == Said::Asked
        {
            form.learn(Said::Heard(said));
        }
    }

    fn save_form(&mut self, tx: &mut Tx) {
        let Some(form) = &mut self.connect.form else { return };
        let (provider, address, key) = (form.id(), form.written_address(), form.written_key());
        form.learn(Said::Saving);
        let saved_address = address.is_some();
        if let Some(base_url) = address {
            self.act(UiAction::Save(vec![Setting::ProviderBaseUrl {
                provider: provider.clone(),
                base_url,
            }]));
        }
        if key.is_empty() {
            if !saved_address {
                self.act(UiAction::RerunDoctor);
            }
            return self.connected(&provider, tx);
        }
        self.act(UiAction::SaveKey { provider, key });
    }

    /// Takes in whether a key is in the keychain.
    pub(crate) fn key_saved(&mut self, provider: &str, failed: Option<String>, tx: &mut Tx) {
        let Some(why) = failed else {
            return self.connected(provider, tx);
        };
        if let Some(form) = self.connect.form.as_mut().filter(|form| form.id() == provider) {
            form.learn(Said::Wrong(format!("The key could not be saved: {why}.")));
        }
    }

    /// A provider can be used from now on. What failed for its key can be tried again.
    fn connected(&mut self, provider: &str, tx: &mut Tx) {
        let live = self.live.iter_mut();
        let others = live.flat_map(|live| live.tales.values_mut());
        let parts = others.chain([&mut self.tale]).flat_map(|tale| tale.talk.iter_mut());
        for part in parts {
            if let Part::Trouble(trouble) = part
                && trouble.provider.as_deref() == Some(provider)
            {
                trouble.wants_key = false;
            }
        }
        if self.connect.form.as_ref().is_some_and(|form| form.id() == provider) {
            self.connect.form = None;
            self.over = None;
            self.say("Connected".to_owned(), false, tx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{check_address, check_name, host};

    #[test]
    fn an_address_names_a_computer_on_the_web() {
        assert_eq!(host("https://api.acme.example/v1"), "api.acme.example");
        assert_eq!(host("http://me:secret@10.0.0.12:8000/v1"), "10.0.0.12:8000");
        assert!(check_address("http://10.0.0.12:8000/v1").is_ok());
        assert!(check_address("https:///v1").is_err());
        assert!(check_address("10.0.0.12").is_err());
    }

    #[test]
    fn a_name_is_one_word() {
        assert!(check_name("Office").is_ok());
        assert!(check_name("my office").is_err());
        assert!(check_name("-lab").is_err());
        assert!(check_name("").is_err());
    }
}
