//! Connects the configured provider: its address, its key and the API format it speaks.

use std::collections::BTreeMap;
use std::pin::Pin;

use ez_core::secrets::KeychainStore;
use ez_models::oauth::CHATGPT_RESPONSES_URL;
use ez_models::{
    AnthropicMessages, BedrockConverse, Catalog, GoogleGemini, Limits, MistralChat, OpenAiChat, OpenAiResponses,
    Provider, Request, compact_at,
};
use ez_protocol::{ApiFormat, AuthMode, Config, Environment, Event, ModelId, ProviderConfig};
use futures_core::Stream;

use crate::error::ConnectError;
use crate::provider_key::{decode_oauth, required_key};

/// A provider ready to answer, and what its model can do.
pub struct Connected {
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
pub struct Configured {
    model: ModelId,
    base_url: Option<String>,
    context_window: Option<u64>,
    providers: BTreeMap<String, ProviderConfig>,
}

impl Configured {
    /// What `cfg` says about its model and its providers.
    pub fn new(cfg: &Config) -> Self {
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
    pub fn set_address(&mut self, provider: &str, address: &str) {
        self.providers.entry(provider.to_owned()).or_default().base_url = Some(address.to_owned());
    }

    /// The configured key variable of a provider, when it has one.
    pub(crate) fn key_env(&self, provider: &str) -> Option<&str> {
        self.providers.get(provider).and_then(|entry| entry.key_env.as_deref())
    }

    /// The configured auth mode of a provider, when explicitly set.
    pub(crate) fn auth_mode(&self, provider: &str) -> Option<AuthMode> {
        self.providers.get(provider).and_then(|entry| entry.auth)
    }

    /// The configured OAuth client id of a provider, when overridden.
    pub(crate) fn oauth_client_id(&self, provider: &str) -> Option<&str> {
        self.providers
            .get(provider)
            .and_then(|entry| entry.oauth_client_id.as_deref())
    }

    /// The address the user gave a provider.
    pub(crate) fn address(&self, provider: &str) -> Option<&str> {
        let entry = self.providers.get(provider).and_then(|entry| entry.base_url.as_deref());
        let legacy = self.base_url.as_deref().filter(|_| self.model.provider == provider);
        let given = |address: &&str| !address.trim().is_empty();
        entry.filter(given).or_else(|| legacy.filter(given))
    }
}

/// Connects the provider of `model` with the key [`find_key_with`] found.
pub fn connect(
    model: &ModelId,
    configured: &Configured,
    catalog: &Catalog,
    env: &Environment,
    key: Option<String>,
) -> Result<Connected, ConnectError> {
    let (mut address, mut format) = target(model, configured, catalog)?;
    let (oauth_account, key) = match key.as_deref().and_then(decode_oauth) {
        Some((acct, token)) => {
            if matches!(model.provider.as_str(), "openai" | "openai-responses")
                && configured.address(&model.provider).is_none()
            {
                address = Some(CHATGPT_RESPONSES_URL.to_owned());
                format = ApiFormat::Responses;
            }
            let bearer = if format == ApiFormat::Gemini {
                format!("Bearer {token}")
            } else {
                token.to_owned()
            };
            (acct.map(str::to_owned), Some(bearer))
        }
        None => (None, key),
    };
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
    let adapter = adapter_with_account(&model.provider, address.as_deref(), format, env, key, oauth_account).map_err(
        |mut error| {
            if let ConnectError::NoKey { variable, .. } = &mut error {
                let listed = listed_provider(catalog, &model.provider).and_then(|entry| entry.key_env.as_deref());
                let key_env = configured.key_env(&model.provider).or(listed);
                *variable = KeychainStore::variable(&model.provider, key_env);
            }
            error
        },
    )?;
    Ok(Connected { adapter, limits })
}

fn listed_provider<'a>(catalog: &'a Catalog, provider: &str) -> Option<&'a ez_protocol::ProviderEntry> {
    catalog.list.provider(if provider == "openai-responses" {
        "openai"
    } else {
        provider
    })
}

/// Resolves where a model answers and which format it speaks.
pub fn target(
    model: &ModelId,
    configured: &Configured,
    catalog: &Catalog,
) -> Result<(Option<String>, ApiFormat), ConnectError> {
    let provider = model.provider.as_str();
    if provider.is_empty() {
        return Err(ConnectError::NoModel);
    }
    let entry = configured.providers.get(provider);
    let user_base = configured.address(provider);
    let listed = listed_provider(catalog, provider);
    let catalog_provider = if provider == "openai-responses" {
        "openai"
    } else {
        provider
    };
    let model_listed = catalog.list.get(&ModelId {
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
        return Err(ConnectError::NoAddress {
            provider: provider.to_owned(),
        });
    }
    Ok((address, format))
}

#[cfg(test)]
fn adapter(
    provider: &str,
    address: Option<&str>,
    format: ApiFormat,
    env: &Environment,
    key: Option<String>,
) -> Result<Adapter, ConnectError> {
    adapter_with_account(provider, address, format, env, key, None)
}

fn adapter_with_account(
    provider: &str,
    address: Option<&str>,
    format: ApiFormat,
    env: &Environment,
    key: Option<String>,
    account_id: Option<String>,
) -> Result<Adapter, ConnectError> {
    if provider.is_empty() {
        return Err(ConnectError::NoModel);
    }
    let at = match (address, format) {
        (Some(address), _) => address.to_owned(),
        (None, ApiFormat::Bedrock) => String::new(),
        (None, _) => {
            return Err(ConnectError::NoAddress {
                provider: provider.to_owned(),
            });
        }
    };
    let key = required_key(provider, format, &at, key)?;
    let refused = |_| ConnectError::NoClient;
    Ok(match format {
        ApiFormat::Anthropic => Adapter::Anthropic(AnthropicMessages::new(provider, at, key).map_err(refused)?),
        ApiFormat::Gemini => Adapter::Gemini(GoogleGemini::new(provider, at, key).map_err(refused)?),
        ApiFormat::Responses => Adapter::Responses(
            OpenAiResponses::new(provider, at, key)
                .map_err(refused)?
                .with_account_id(account_id),
        ),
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
