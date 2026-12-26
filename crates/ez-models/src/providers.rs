//! Providers ez knows, their API formats, and the built-in address table.

use std::net::IpAddr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The wire format a provider speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApiFormat {
    /// OpenAI Chat Completions.
    Chat,
    /// OpenAI Responses.
    Responses,
    /// Anthropic Messages.
    Anthropic,
    /// Google Gemini.
    Gemini,
    /// Mistral Chat.
    Mistral,
    /// AWS Bedrock Converse.
    Bedrock,
}

/// One provider: its name, where it answers, and which format it speaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProviderEntry {
    /// Provider identifier, such as `anthropic`.
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Where requests go, when known.
    pub address: Option<String>,
    /// The wire format it speaks.
    pub format: ApiFormat,
    /// The variable its own documentation keeps the key in, when that is not the one its name gives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_env: Option<String>,
    /// Its page about models and keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
}

struct Builtin {
    id: &'static str,
    name: &'static str,
    address: Option<&'static str>,
    format: ApiFormat,
}

const BUILTIN: &[Builtin] = &[
    Builtin {
        id: "anthropic",
        name: "Anthropic",
        address: Some("https://api.anthropic.com/v1"),
        format: ApiFormat::Anthropic,
    },
    Builtin {
        id: "bedrock",
        name: "Amazon Bedrock",
        address: None,
        format: ApiFormat::Bedrock,
    },
    Builtin {
        id: "cerebras",
        name: "Cerebras",
        address: Some("https://api.cerebras.ai/v1"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "cohere",
        name: "Cohere",
        address: Some("https://api.cohere.ai/compatibility/v1"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "deepinfra",
        name: "DeepInfra",
        address: Some("https://api.deepinfra.com/v1/openai"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "deepseek",
        name: "DeepSeek",
        address: Some("https://api.deepseek.com/v1"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "gemini",
        name: "Google Gemini",
        address: Some("https://generativelanguage.googleapis.com"),
        format: ApiFormat::Gemini,
    },
    Builtin {
        id: "google",
        name: "Google",
        address: Some("https://generativelanguage.googleapis.com"),
        format: ApiFormat::Gemini,
    },
    Builtin {
        id: "groq",
        name: "Groq",
        address: Some("https://api.groq.com/openai/v1"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "lmstudio",
        name: "LM Studio",
        address: Some("http://localhost:1234/v1"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "mistral",
        name: "Mistral",
        address: Some("https://api.mistral.ai/v1"),
        format: ApiFormat::Mistral,
    },
    Builtin {
        id: "ollama",
        name: "Ollama",
        address: Some("http://localhost:11434/v1"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "openai",
        name: "OpenAI",
        address: Some("https://api.openai.com/v1"),
        format: ApiFormat::Responses,
    },
    Builtin {
        id: "openrouter",
        name: "OpenRouter",
        address: Some("https://openrouter.ai/api/v1"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "perplexity",
        name: "Perplexity",
        address: Some("https://api.perplexity.ai"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "togetherai",
        name: "Together AI",
        address: Some("https://api.together.xyz/v1"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "venice",
        name: "Venice AI",
        address: Some("https://api.venice.ai/api/v1"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "vercel",
        name: "Vercel AI Gateway",
        address: Some("https://ai-gateway.vercel.sh/v1"),
        format: ApiFormat::Chat,
    },
    Builtin {
        id: "xai",
        name: "xAI",
        address: Some("https://api.x.ai/v1"),
        format: ApiFormat::Chat,
    },
];

/// The built-in provider table, in alphabetical order.
pub fn builtin_providers() -> impl Iterator<Item = ProviderEntry> {
    BUILTIN.iter().map(|entry| ProviderEntry {
        id: entry.id.to_owned(),
        name: entry.name.to_owned(),
        address: entry.address.map(str::to_owned),
        format: entry.format,
        key_env: key_envs_for(entry.id).first().map(|name| (*name).to_owned()),
        docs: None,
    })
}

/// The environment variables a provider's documentation names for its key, most standard first.
pub fn key_envs_for(provider: &str) -> &'static [&'static str] {
    KEY_ENVS
        .iter()
        .find(|(ids, _)| ids.contains(&provider))
        .map(|(_, envs)| *envs)
        .unwrap_or(&[])
}

const KEY_ENVS: &[(&[&str], &[&str])] = &[
    (&["anthropic"], &["ANTHROPIC_API_KEY"]),
    (&["openai", "openai-responses"], &["OPENAI_API_KEY"]),
    (&["openrouter"], &["OPENROUTER_API_KEY"]),
    (
        &["google", "gemini"],
        &["GOOGLE_API_KEY", "GOOGLE_GENERATIVE_AI_API_KEY", "GEMINI_API_KEY"],
    ),
    (&["deepseek"], &["DEEPSEEK_API_KEY"]),
    (&["mistral"], &["MISTRAL_API_KEY"]),
    (
        &["zhipu", "zhipuai", "zai", "zai-coding-plan", "zhipuai-coding-plan"],
        &["ZHIPU_API_KEY"],
    ),
    (&["moonshot", "moonshotai", "moonshotai-cn"], &["MOONSHOT_API_KEY"]),
    (&["togetherai"], &["TOGETHER_API_KEY"]),
    (&["vercel"], &["AI_GATEWAY_API_KEY"]),
    (&["fireworks", "fireworks-ai"], &["FIREWORKS_API_KEY"]),
    (&["opencode", "opencode-go", "opencode-free"], &["OPENCODE_API_KEY"]),
    (&["commandcode"], &["CMD_API_KEY"]),
    (&["alibaba", "alibaba-cn"], &["DASHSCOPE_API_KEY"]),
    (&["bedrock", "amazon-bedrock"], &["AWS_BEARER_TOKEN_BEDROCK"]),
    (&["groq"], &["GROQ_API_KEY"]),
    (&["cerebras"], &["CEREBRAS_API_KEY"]),
    (&["xai"], &["XAI_API_KEY"]),
    (&["perplexity"], &["PERPLEXITY_API_KEY"]),
    (&["venice"], &["VENICE_API_KEY"]),
    (&["cohere"], &["COHERE_API_KEY"]),
    (&["deepinfra"], &["DEEPINFRA_API_KEY"]),
    (&["nvidia"], &["NVIDIA_API_KEY"]),
    (&["minimax", "minimax-cn"], &["MINIMAX_API_KEY"]),
    (&["stepfun"], &["STEPFUN_API_KEY"]),
    (&["synthetic"], &["SYNTHETIC_API_KEY"]),
    (&["zenmux"], &["ZENMUX_API_KEY"]),
    (&["kilo", "kilo-code"], &["KILO_API_KEY"]),
    (&["llmgateway"], &["LLMGATEWAY_API_KEY"]),
    (&["inception"], &["INCEPTION_API_KEY"]),
    (&["github-copilot"], &["COPILOT_GITHUB_TOKEN"]),
];

/// Whether the list may name this variable for a key. The list comes over the network, so it cannot point at
/// another provider's key.
pub(crate) fn key_variable(provider: &str, name: &str) -> bool {
    let plain = name.bytes().next().is_some_and(|byte| byte.is_ascii_uppercase())
        && name
            .bytes()
            .all(|byte| matches!(byte, b'A'..=b'Z' | b'0'..=b'9' | b'_'));
    if !plain {
        return false;
    }
    let known = key_envs_for(provider);
    if known.contains(&name) {
        return true;
    }
    if !known.is_empty() || KEY_ENVS.iter().any(|(_, names)| names.contains(&name)) {
        return false;
    }
    name.ends_with("_API_KEY")
}

/// The API format an npm client library speaks. Unknown libraries use Chat.
pub fn format_for_npm(npm: &str) -> ApiFormat {
    match npm {
        "@ai-sdk/anthropic" => ApiFormat::Anthropic,
        "@ai-sdk/openai" => ApiFormat::Responses,
        "@ai-sdk/google" => ApiFormat::Gemini,
        "@ai-sdk/mistral" => ApiFormat::Mistral,
        "@ai-sdk/amazon-bedrock" => ApiFormat::Bedrock,
        _ => ApiFormat::Chat,
    }
}

/// Keeps a list address only when it is https to a public host name with no placeholders.
pub(crate) fn trusted_address(address: &str) -> Option<String> {
    if address.contains("${") {
        return None;
    }
    let url = reqwest::Url::parse(address).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let authority = address
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or("")
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = url.host_str()?;
    let lower = host.trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase();
    if lower.is_empty() || lower == "localhost" || lower.ends_with(".localhost") {
        return None;
    }
    if lower.parse::<IpAddr>().is_ok() {
        return None;
    }
    Some(address.to_owned())
}

#[cfg(test)]
mod tests;
