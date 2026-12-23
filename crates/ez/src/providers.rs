//! Connects the configured provider: its address, its key and the API format it speaks.

use std::pin::Pin;

use anyhow::{Result, anyhow, bail};
use ez_core::config::Config;
use ez_core::secrets::KeychainStore;
use ez_models::{
    AnthropicMessages, BedrockConverse, Catalog, GoogleGemini, Limits, MistralChat, OpenAiChat, OpenAiResponses,
    Provider, Request, compact_at, local_address,
};
use ez_protocol::{Event, ModelId};
use ez_tools::Environment;
use futures_core::Stream;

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
        }
    }
}

/// Connects the provider of `model`, with the keys in `env` or the keychain.
pub(crate) fn connect(
    model: &ModelId,
    configured: &Configured,
    catalog: &Catalog,
    env: &Environment,
) -> Result<Connected> {
    let same = configured.model.provider == model.provider;
    let base_url = configured.base_url.as_deref().filter(|_| same);
    let mut limits = catalog.limits(model);
    if let Some(window) = configured.context_window
        && configured.model == *model
        // A server on this computer may tell what its model can hold at most, not what it is set to.
        && (catalog.get(model).is_none() || local_address(&model.provider).is_some())
    {
        limits.compact_at = compact_at(window, None, limits.max_output);
    }
    Ok(Connected {
        adapter: adapter(&model.provider, base_url, env)?,
        limits,
    })
}

fn adapter(provider: &str, base_url: Option<&str>, env: &Environment) -> Result<Adapter> {
    if provider.is_empty() {
        bail!("no model picked; use /models, or --model provider/model");
    }
    let key = required_key(provider, base_url, env)?;
    let at = |default: &'static str| base_url.unwrap_or(default).to_owned();
    let refused = |error: reqwest::Error| anyhow!("cannot reach {provider}: {error}");
    Ok(match provider {
        "anthropic" => Adapter::Anthropic(
            AnthropicMessages::new("anthropic", at("https://api.anthropic.com"), key).map_err(refused)?,
        ),
        "google" | "gemini" => Adapter::Gemini(
            GoogleGemini::new("google", at("https://generativelanguage.googleapis.com"), key).map_err(refused)?,
        ),
        // OpenAI's older chat format takes no tools from a model that thinks. Other servers speak only that one.
        "openai" | "openai-responses" if provider == "openai-responses" || base_url.is_none() => {
            Adapter::Responses(OpenAiResponses::new("openai", at("https://api.openai.com/v1"), key).map_err(refused)?)
        }
        "mistral" => Adapter::Mistral(MistralChat::new(at("https://api.mistral.ai/v1"), key).map_err(refused)?),
        "bedrock" => {
            let region = env.get("AWS_REGION").unwrap_or("us-east-1").to_owned();
            let bedrock = BedrockConverse::new(region, key).map_err(refused)?;
            Adapter::Bedrock(match base_url {
                Some(base) => bedrock.with_base_url(base.to_owned()),
                None => bedrock,
            })
        }
        other => {
            let Some(base) = base_url.or_else(|| chat_address(other)) else {
                bail!("ez does not know where {other} is; set base_url in config.jsonc");
            };
            Adapter::Chat(OpenAiChat::new(other, base, key).map_err(refused)?)
        }
    })
}

/// Where the known providers that speak the Chat Completions format answer.
fn chat_address(provider: &str) -> Option<&'static str> {
    match provider {
        "openrouter" => Some("https://openrouter.ai/api/v1"),
        "deepseek" => Some("https://api.deepseek.com/v1"),
        _ => local_address(provider),
    }
}

fn required_key(provider: &str, base_url: Option<&str>, env: &Environment) -> Result<String> {
    if let Some(key) = KeychainStore.resolve_provider_key(provider, |name| env.get(name)) {
        return Ok(key);
    }
    let local = local_address(provider).is_some()
        || base_url.is_some_and(|url| url.contains("127.0.0.1") || url.contains("localhost"));
    if local {
        return Ok(String::new());
    }
    let variable = KeychainStore::env_var_for(provider).unwrap_or("API key");
    bail!("No API key for `{provider}`. Add one with /login, or export {variable}.")
}

#[cfg(test)]
mod tests {
    use super::adapter;
    use ez_tools::Environment;

    #[test]
    fn an_unknown_provider_never_gets_another_ones_address() {
        let env = Environment::default();
        let missing = adapter("nobody-knows-this", None, &env)
            .err()
            .map(|error| error.to_string());
        assert!(missing.is_some_and(|text| text.contains("nobody-knows-this")));
        assert!(adapter("nobody-knows-this", Some("http://127.0.0.1:9/v1"), &env).is_ok());
        assert!(adapter("ollama", None, &env).is_ok());
    }
}
