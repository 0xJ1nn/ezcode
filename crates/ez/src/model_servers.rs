//! Asks the servers the user configured, and the local ones, which models they have.

use std::collections::BTreeSet;

use ez_core::Config;
use ez_models::{ModelEntry, installed_models, is_here, local_address, wants_key};
use ez_tools::Environment;

use crate::provider_key::{find_key, key_allowed};
use crate::providers::Configured;

/// The servers the user configured, as `(provider, address)`.
fn server_entries(cfg: &Config) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for (provider, settings) in &cfg.providers {
        if let Some(address) = settings
            .base_url
            .as_deref()
            .filter(|address| !address.trim().is_empty())
        {
            entries.push((provider.clone(), address.to_owned()));
        }
    }
    let top_used = cfg
        .providers
        .get(&cfg.provider)
        .and_then(|entry| entry.base_url.as_deref())
        .is_some_and(|address| !address.trim().is_empty());
    if !cfg.provider.is_empty()
        && !top_used
        && let Some(address) = cfg.base_url.as_deref().filter(|address| !address.trim().is_empty())
    {
        entries.push((cfg.provider.clone(), address.to_owned()));
    }
    entries
}

/// The providers whose server is to be asked with a key: it is elsewhere, or it listed nothing without one and says
/// it wants one. Any other server nearby is no reason to open the keychain, and gets no key.
pub(crate) async fn wanting_keys(cfg: &Config, listed: &[ModelEntry]) -> BTreeSet<String> {
    let mut wanting = BTreeSet::new();
    for (provider, address) in server_entries(cfg) {
        let silent = local_address(&provider).is_none() && !listed.iter().any(|entry| entry.provider == provider);
        if !is_here(&address) || (silent && wants_key(&address).await) {
            wanting.insert(provider);
        }
    }
    wanting
}

/// Asks Ollama, LM Studio and the user's own servers on this computer or the local network. No key is sent.
pub(crate) async fn models_here(cfg: &Config) -> Vec<ModelEntry> {
    let servers = server_entries(cfg);
    let refs: Vec<_> = servers
        .iter()
        .filter(|(_, address)| is_here(address))
        .map(|(provider, address)| (provider.as_str(), address.as_str(), None))
        .collect();
    installed_models(&refs).await
}

/// Asks the user's configured servers and the local servers for their models, those of `wanting` with their key.
/// The keychain can first ask the user for its password.
pub(crate) async fn configured_models(cfg: &Config, env: &Environment, wanting: &BTreeSet<String>) -> Vec<ModelEntry> {
    let mut servers = Vec::new();
    let configured = Configured::new(cfg);
    for (provider, address) in server_entries(cfg) {
        // The keychain is not opened for a key that may not be sent.
        let key = if wanting.contains(&provider) && key_allowed(&address) {
            find_key(&provider, &configured, None, env).await
        } else {
            None
        };
        servers.push((provider, key, address));
    }
    let refs: Vec<(&str, &str, Option<&str>)> = servers
        .iter()
        .map(|(provider, key, address)| (provider.as_str(), address.as_str(), key.as_deref()))
        .collect();
    installed_models(&refs).await
}
