//! Connects the configured provider: its address, its key and the API format it speaks.

use std::collections::BTreeMap;
use std::fmt;
use std::pin::Pin;

use anyhow::{Result, anyhow, bail};
use ez_core::ProviderConfig;
use ez_core::config::Config;
use ez_core::secrets::KeychainStore;
use ez_models::{
    AnthropicMessages, ApiFormat, BedrockConverse, Catalog, GoogleGemini, Limits, MistralChat, OpenAiChat,
    OpenAiResponses, Provider, Request, compact_at,
};
use ez_protocol::{Event, ModelId};
use ez_tools::{Environment, NO_CLIENT};
use futures_core::Stream;

use crate::provider_key::{NoKey, required_key};

/// A provider ready to answer, and what its model can do.
pub(crate) struct Connected {
    adapter: Adapter,
    limits: Limits,
}

/// One adapter per format.
enum Adapter {
    Anthropic(AnthropicMessages),
    Bedrock(BedrockConverse),
    Chat(OpenAiChat),
    Gemini(GoogleGemini),
    Mistral(MistralChat),
    Responses(OpenAiResponses),
}

impl Provider for Connected {
    fn stream(&self, mut request: Request) -> impl Stream<Item = Event> + Send {
        request.limits = self.limits.clone();
        let stream: Pin<Box<dyn Stream<Item = Event> + Send + '_>> = match &self.adapter {
            Adapter::Anthropic(provider) => Box::pin(provider.stream(request)),
            Adapter::Bedrock(provider) => Box::pin(provider.stream(request)),
            Adapter::Chat(provider) => Box::pin(provider.stream(request)),
            Adapter::Gemini(provider) => Box::pin(provider.stream(request)),
            Adapter::Mistral(provider) => Box::pin(provider.stream(request)),
            Adapter::Responses(provider) => Box::pin(provider.stream(request)),
        };
        stream
    }

    fn limits(&self) -> Limits {
        self.limits.clone()
    }
}

/// What the config says about the model it names. It never applies to another provider.
#[derive(Debug, Clone)]
pub(crate) struct Configured {
    model: ModelId,
    base_url: Option<String>,
    context_window: Option<u64>,
    providers: BTreeMap<String, ProviderConfig>,
}

impl Configured {
    pub(crate) fn new(cfg: &Config) -> Self {
        Self {
            model: ModelId {
                provider: cfg.provider.clone(),
                id: cfg.model.clone(),
            },
            base_url: cfg.base_url.clone(),
            context_window: cfg.context_window,
            providers: cfg.providers.clone(),
        }
    }

    /// Takes in the address the user just gave a provider.
    pub(crate) fn set_address(&mut self, provider: &str, address: &str) {
        self.providers.entry(provider.to_owned()).or_default().base_url = Some(address.to_owned());
    }

    /// The configured key variable of a provider, when it has one.
    pub(crate) fn key_env(&self, provider: &str) -> Option<&str> {
        self.providers.get(provider).and_then(|entry| entry.key_env.as_deref())
    }

    /// The address the user gave a provider.
    pub(crate) fn address(&self, provider: &str) -> Option<&str> {
        let entry = self.providers.get(provider).and_then(|entry| entry.base_url.as_deref());
        let legacy = self.base_url.as_deref().filter(|_| self.model.provider == provider);
        let given = |address: &&str| !address.trim().is_empty();
        entry.filter(given).or_else(|| legacy.filter(given))
    }
}

/// There is no address for a provider whose catalog entry has none.
#[derive(Debug)]
pub(crate) struct NoAddress {
    pub(crate) provider: String,
}

impl fmt::Display for NoAddress {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "ez does not know where {} is; set providers.{}.base_url in config.jsonc, or pass --base-url <url>",
            self.provider, self.provider
        )
    }
}

impl std::error::Error for NoAddress {}

/// Connects the provider of `model` with the key [`find_key_with`] found.
pub(crate) fn connect(
    model: &ModelId,
    configured: &Configured,
    catalog: &Catalog,
    env: &Environment,
    key: Option<String>,
) -> Result<Connected> {
    let (address, format) = target(model, configured, catalog)?;
    let mut limits = catalog.limits(model);
    let entry = configured.providers.get(&model.provider);
    let spec = entry.and_then(|provider| provider.models.get(&model.id));
    if let Some(max_output) = spec.and_then(|model| model.max_output) {
        limits.max_output = Some(max_output);
        limits.compact_at = catalog.compact_at(model, limits.max_output);
    }
    let own_window = spec.and_then(|model| model.context_window).filter(|window| *window > 0);
    let old_window = (configured.model == *model)
        .then_some(configured.context_window)
        .flatten()
        .filter(|window| *window > 0);
    if let Some(window) = own_window.or(old_window) {
        limits.context_window = Some(window);
        limits.compact_at = compact_at(window, None, limits.max_output);
    }
    let adapter = adapter(&model.provider, address.as_deref(), format, env, key).map_err(|mut error| {
        if let Some(no_key) = error.downcast_mut::<NoKey>() {
            let listed = listed_provider(catalog, &model.provider).and_then(|entry| entry.key_env.as_deref());
            let key_env = configured.key_env(&model.provider).or(listed);
            no_key.variable = KeychainStore::variable(&model.provider, key_env);
        }
        error
    })?;
    Ok(Connected { adapter, limits })
}

fn listed_provider<'a>(catalog: &'a Catalog, provider: &str) -> Option<&'a ez_models::ProviderEntry> {
    catalog.provider(if provider == "openai-responses" {
        "openai"
    } else {
        provider
    })
}

/// Resolves where a model answers and which format it speaks.
pub(crate) fn target(
    model: &ModelId,
    configured: &Configured,
    catalog: &Catalog,
) -> Result<(Option<String>, ApiFormat)> {
    let provider = model.provider.as_str();
    if provider.is_empty() {
        bail!("no model picked; use /models, or --model provider/model");
    }
    let entry = configured.providers.get(provider);
    let user_base = configured.address(provider);
    let listed = listed_provider(catalog, provider);
    let catalog_provider = if provider == "openai-responses" {
        "openai"
    } else {
        provider
    };
    let model_listed = catalog.get(&ModelId {
        provider: catalog_provider.to_owned(),
        id: model.id.clone(),
    });
    let address = user_base
        .map(str::to_owned)
        .or_else(|| model_listed.and_then(|entry| entry.address.clone()))
        .or_else(|| listed.and_then(|entry| entry.address.clone()));
    let format = if let Some(format) = entry
        .and_then(|settings| settings.format)
        .or_else(|| model_listed.and_then(|entry| entry.format))
    {
        format
    } else if provider == "openai-responses" {
        ApiFormat::Responses
    } else if provider == "openai" && user_base.is_some() {
        ApiFormat::Chat
    } else {
        listed.map(|entry| entry.format).unwrap_or(ApiFormat::Chat)
    };
    if address.is_none() && format != ApiFormat::Bedrock {
        return Err(NoAddress {
            provider: provider.to_owned(),
        }
        .into());
    }
    Ok((address, format))
}

fn adapter(
    provider: &str,
    address: Option<&str>,
    format: ApiFormat,
    env: &Environment,
    key: Option<String>,
) -> Result<Adapter> {
    if provider.is_empty() {
        bail!("no model picked; use /models, or --model provider/model");
    }
    let at = match (address, format) {
        (Some(address), _) => address.to_owned(),
        (None, ApiFormat::Bedrock) => String::new(),
        (None, _) => {
            return Err(NoAddress {
                provider: provider.to_owned(),
            }
            .into());
        }
    };
    let key = required_key(provider, format, &at, key)?;
    let refused = |_: reqwest::Error| anyhow!(NO_CLIENT);
    Ok(match format {
        ApiFormat::Anthropic => Adapter::Anthropic(AnthropicMessages::new(provider, at, key).map_err(refused)?),
        ApiFormat::Gemini => Adapter::Gemini(GoogleGemini::new(provider, at, key).map_err(refused)?),
        ApiFormat::Responses => Adapter::Responses(OpenAiResponses::new(provider, at, key).map_err(refused)?),
        ApiFormat::Chat => Adapter::Chat(OpenAiChat::new(provider, at, key).map_err(refused)?),
        ApiFormat::Mistral => Adapter::Mistral(MistralChat::new(at, key).map_err(refused)?),
        ApiFormat::Bedrock => {
            let region = env.get("AWS_REGION").unwrap_or("us-east-1").to_owned();
            let bedrock = BedrockConverse::new(region, key).map_err(refused)?;
            Adapter::Bedrock(match address {
                Some(base) => bedrock.with_base_url(base.to_owned()),
                None => bedrock,
            })
        }
    })
}

#[cfg(test)]
mod tests;
