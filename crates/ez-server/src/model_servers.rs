//! Asks the servers the user configured, and the local ones, which models they have.

use std::collections::BTreeSet;

use ez_models::{Catalog, installed_models_with, is_here, local_address, ollama_runs, wants_key_for};
use ez_protocol::{ApiFormat, Config, Environment, ModelEntry};

use crate::provider_key::{find_key_with, key_allowed};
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

/// The provider names that currently have a configured server address in `cfg`.
pub(crate) fn configured_providers(cfg: &Config) -> BTreeSet<String> {
    server_entries(cfg).into_iter().map(|(provider, _)| provider).collect()
}

fn catalog_provider<'a>(catalog: &'a Catalog, provider: &str) -> Option<&'a ez_protocol::ProviderEntry> {
    catalog.list.provider(if provider == "openai-responses" {
        "openai"
    } else {
        provider
    })
}

fn format_for(cfg: &Config, catalog: &Catalog, provider: &str, address: &str) -> ApiFormat {
    if let Some(format) = cfg.providers.get(provider).and_then(|entry| entry.format) {
        return format;
    }
    if provider == "openai-responses" {
        return ApiFormat::Responses;
    }
    if provider == "openai" && !address.trim().is_empty() {
        return ApiFormat::Chat;
    }
    catalog_provider(catalog, provider)
        .map(|entry| entry.format)
        .unwrap_or(ApiFormat::Chat)
}

/// The providers whose server is to be asked with a key: it is elsewhere, or it listed nothing without one and says
/// it wants one. Any other server nearby is no reason to open the keychain, and gets no key.
pub(crate) async fn wanting_keys(cfg: &Config, listed: &[ModelEntry], catalog: &Catalog) -> BTreeSet<String> {
    let mut wanting = BTreeSet::new();
    for (provider, address) in server_entries(cfg) {
        let silent = local_address(&provider).is_none() && !listed.iter().any(|entry| entry.provider == provider);
        let format = format_for(cfg, catalog, &provider, &address);
        if !is_here(&address) || (silent && wants_key_for(&provider, format, &address).await) {
            wanting.insert(provider);
        }
    }
    wanting
}

/// Whether Ollama runs here and has no models yet.
pub(crate) async fn ollama_is_empty(cfg: &Config, installed: &[ModelEntry]) -> bool {
    const OLLAMA: &str = "ollama";
    if installed.iter().any(|entry| entry.provider == OLLAMA) {
        return false;
    }
    let own = cfg.providers.get(OLLAMA).and_then(|entry| entry.base_url.as_deref());
    ollama_runs(own.filter(|address| !address.trim().is_empty())).await
}

/// Asks Ollama, LM Studio and the user's own servers on this computer or the local network. No key is sent.
pub async fn models_here(cfg: &Config, catalog: &Catalog) -> Vec<ModelEntry> {
    let servers = server_entries(cfg);
    let refs: Vec<(&str, &str, ApiFormat, Option<&str>)> = servers
        .iter()
        .filter(|(_, address)| is_here(address))
        .map(|(provider, address)| {
            (
                provider.as_str(),
                address.as_str(),
                format_for(cfg, catalog, provider, address),
                None,
            )
        })
        .collect();
    installed_models_with(&refs).await
}

/// Asks the user's configured servers and the local servers for their models, those of `wanting` with their key.
/// The keychain can first ask the user for its password.
pub(crate) async fn configured_models(
    cfg: &Config,
    env: &Environment,
    wanting: &BTreeSet<String>,
    catalog: &Catalog,
) -> Vec<ModelEntry> {
    let configured = Configured::new(cfg);
    let mut asked = Vec::new();
    for (provider, address) in server_entries(cfg) {
        let format = format_for(cfg, catalog, &provider, &address);
        let listed = catalog_provider(catalog, &provider).and_then(|entry| entry.key_env.as_deref());
        // The keychain is not opened for a key that may not be sent.
        let key = if wanting.contains(&provider) && key_allowed(&address) {
            find_key_with(&provider, &configured, listed, env).await
        } else {
            None
        };
        asked.push((provider, key, address, format));
    }
    let refs: Vec<(&str, &str, ApiFormat, Option<&str>)> = asked
        .iter()
        .map(|(provider, key, address, format)| (provider.as_str(), address.as_str(), *format, key.as_deref()))
        .collect();
    installed_models_with(&refs).await
}

#[cfg(test)]
mod tests {
    use super::format_for;
    use ez_models::Catalog;
    use ez_protocol::{ApiFormat, Config};

    #[test]
    fn configured_servers_use_the_config_or_catalog_format() {
        let catalog = Catalog::builtin();
        let cfg = Config::default();
        assert_eq!(
            format_for(&cfg, &catalog, "anthropic", "https://api.anthropic.com/v1"),
            ApiFormat::Anthropic
        );
        assert_eq!(
            format_for(&cfg, &catalog, "google", "https://generativelanguage.googleapis.com"),
            ApiFormat::Gemini
        );
        assert_eq!(
            format_for(&cfg, &catalog, "openai", "https://models.example/v1"),
            ApiFormat::Chat
        );
        assert_eq!(
            format_for(&cfg, &catalog, "openai-responses", "https://models.example/v1"),
            ApiFormat::Responses
        );
        let mut cfg = Config::default();
        cfg.providers.insert(
            "anthropic".to_owned(),
            ez_protocol::ProviderConfig {
                format: Some(ApiFormat::Chat),
                ..Default::default()
            },
        );
        assert_eq!(
            format_for(&cfg, &catalog, "anthropic", "https://models.example/v1"),
            ApiFormat::Chat
        );
    }
}
