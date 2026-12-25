//! Connects the configured provider: its address, its key and the API format it speaks.

use std::fmt;
use std::pin::Pin;

use anyhow::{Result, anyhow, bail};
use ez_core::config::Config;
use ez_core::secrets::KeychainStore;
use ez_models::{
    AnthropicMessages, BedrockConverse, Catalog, GoogleGemini, Limits, MistralChat, OpenAiChat, OpenAiResponses,
    Provider, Request, compact_at, local_address,
};
use ez_protocol::{Event, ModelId};
use ez_tools::{Environment, NO_CLIENT};
use futures_core::Stream;
use tokio::sync::oneshot;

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

/// There is no key for a provider that needs one.
#[derive(Debug)]
pub(crate) struct NoKey {
    pub(crate) provider: String,
}

impl fmt::Display for NoKey {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "No API key for `{}`. Add one with /login", self.provider)?;
        match KeychainStore::env_var_for(&self.provider) {
            Some(variable) => write!(out, ", or export {variable}."),
            None => out.write_str("."),
        }
    }
}

impl std::error::Error for NoKey {}

/// The key of a provider, from the keychain or `env`. The keychain can first ask the user for its password, so
/// this can take as long as they do.
pub(crate) async fn find_key(provider: &str, env: &Environment) -> Option<String> {
    // The servers ez knows on this computer take none.
    if local_address(provider).is_some() {
        return None;
    }
    let (provider, env) = (provider.to_owned(), env.clone());
    let (answer, asked) = oneshot::channel();
    // A thread of its own: a runtime waits for its blocking tasks when it ends, and nobody waits for this.
    std::thread::spawn(move || answer.send(KeychainStore.resolve_provider_key(&provider, |name| env.get(name))));
    asked.await.ok().flatten()
}

/// Connects the provider of `model` with the key [`find_key`] found.
pub(crate) fn connect(
    model: &ModelId,
    configured: &Configured,
    catalog: &Catalog,
    env: &Environment,
    key: Option<String>,
) -> Result<Connected> {
    let same = configured.model.provider == model.provider;
    let base_url = configured.base_url.as_deref().filter(|_| same);
    let mut limits = catalog.limits(model);
    if let Some(window) = configured.context_window
        && window > 0
        && configured.model == *model
    {
        limits.compact_at = compact_at(window, None, limits.max_output);
    }
    Ok(Connected {
        adapter: adapter(&model.provider, base_url, env, key)?,
        limits,
    })
}

fn adapter(provider: &str, base_url: Option<&str>, env: &Environment, key: Option<String>) -> Result<Adapter> {
    if provider.is_empty() {
        bail!("no model picked; use /models, or --model provider/model");
    }
    let key = required_key(provider, base_url, key)?;
    let at = |default: &'static str| base_url.unwrap_or(default).to_owned();
    let refused = |_: reqwest::Error| anyhow!(NO_CLIENT);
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
                return Err(nowhere(other));
            };
            Adapter::Chat(OpenAiChat::new(other, base, key).map_err(refused)?)
        }
    })
}

fn nowhere(provider: &str) -> anyhow::Error {
    anyhow!("ez does not know where {provider} is; set base_url in config.jsonc")
}

/// Where the known providers that speak the Chat Completions format answer.
fn chat_address(provider: &str) -> Option<&'static str> {
    match provider {
        "openrouter" => Some("https://openrouter.ai/api/v1"),
        "deepseek" => Some("https://api.deepseek.com/v1"),
        _ => local_address(provider),
    }
}

fn required_key(provider: &str, base_url: Option<&str>, key: Option<String>) -> Result<String> {
    if let Some(key) = key {
        return Ok(key);
    }
    let local = local_address(provider).is_some()
        || base_url.is_some_and(|url| url.contains("127.0.0.1") || url.contains("localhost"));
    if local {
        return Ok(String::new());
    }
    if base_url.is_none() && KeychainStore::env_var_for(provider).is_none() {
        return Err(nowhere(provider));
    }
    let provider = provider.to_owned();
    Err(NoKey { provider }.into())
}

#[cfg(test)]
mod tests {
    use super::{Configured, NoKey, adapter, connect};
    use ez_core::Config;
    use ez_models::{Catalog, compact_at};
    use ez_protocol::ModelId;
    use ez_tools::Environment;

    #[test]
    fn the_configured_window_counts_for_a_listed_model_too() {
        let catalog = Catalog::builtin();
        let model = ModelId {
            provider: "anthropic".to_owned(),
            id: "claude-sonnet-5-5".to_owned(),
        };
        assert!(catalog.get(&model).is_some());
        let cfg = Config {
            provider: model.provider.clone(),
            model: model.id.clone(),
            context_window: Some(42_000),
            ..Config::default()
        };
        let key = Some("key".to_owned());
        let connected = connect(&model, &Configured::new(&cfg), &catalog, &Environment::default(), key);
        let limits = connected.ok().map(|connected| connected.limits);
        assert!(limits.is_some_and(|limits| limits.compact_at == compact_at(42_000, None, limits.max_output)));
    }

    #[test]
    fn an_unknown_provider_never_gets_another_ones_address() {
        let env = Environment::default();
        let missing = adapter("nobody-knows-this", None, &env, None)
            .err()
            .map(|error| error.to_string());
        assert!(missing.is_some_and(|text| text.contains("does not know where nobody-knows-this is")));
        assert!(adapter("nobody-knows-this", Some("http://127.0.0.1:9/v1"), &env, None).is_ok());
        assert!(adapter("ollama", None, &env, None).is_ok());
    }

    #[test]
    fn a_known_address_without_a_key_says_which_provider_needs_one() {
        let refused = adapter(
            "nobody-knows-this",
            Some("https://models.invalid/v1"),
            &Environment::default(),
            None,
        );
        let missing = refused.err().and_then(|error| error.downcast::<NoKey>().ok());
        assert_eq!(
            missing.map(|error| error.provider).as_deref(),
            Some("nobody-knows-this")
        );
    }
}
