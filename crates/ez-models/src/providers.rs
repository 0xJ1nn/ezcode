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
        key_env: None,
        docs: None,
    })
}

/// Whether the list may name this variable for a key. The list comes over the network, so it cannot point at
/// anything else in the environment, nor at the key of a provider ez knows itself.
pub(crate) fn key_variable(name: &str) -> bool {
    let plain = name
        .bytes()
        .all(|byte| matches!(byte, b'A'..=b'Z' | b'0'..=b'9' | b'_'));
    let is_key = name.ends_with("_API_KEY") && name.starts_with(|first: char| first.is_ascii_uppercase());
    let owner = name.trim_end_matches("_API_KEY").to_ascii_lowercase();
    plain && is_key && !BUILTIN.iter().any(|entry| entry.id == owner)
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
mod tests {
    use super::{ApiFormat, builtin_providers, format_for_npm, trusted_address};

    #[test]
    fn the_table_is_alphabetical_and_has_the_fixed_addresses() {
        let table: Vec<_> = builtin_providers().collect();
        let ids: Vec<_> = table.iter().map(|entry| entry.id.as_str()).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted);
        let find = |id: &str| table.iter().find(|entry| entry.id == id);
        assert_eq!(
            find("anthropic").and_then(|entry| entry.address.as_deref()),
            Some("https://api.anthropic.com/v1")
        );
        assert_eq!(find("openai").map(|entry| entry.format), Some(ApiFormat::Responses));
        assert_eq!(find("google").map(|entry| entry.format), Some(ApiFormat::Gemini));
        assert_eq!(find("gemini").map(|entry| entry.format), Some(ApiFormat::Gemini));
        assert_eq!(find("bedrock").and_then(|entry| entry.address.as_deref()), None);
        assert_eq!(find("bedrock").map(|entry| entry.format), Some(ApiFormat::Bedrock));
        assert_eq!(
            find("groq").and_then(|entry| entry.address.as_deref()),
            Some("https://api.groq.com/openai/v1")
        );
        assert_eq!(
            find("ollama").and_then(|entry| entry.address.as_deref()),
            Some("http://localhost:11434/v1")
        );
        assert_eq!(
            find("lmstudio").and_then(|entry| entry.address.as_deref()),
            Some("http://localhost:1234/v1")
        );
    }

    #[test]
    fn npm_names_choose_the_api_format() {
        assert_eq!(format_for_npm("@ai-sdk/anthropic"), ApiFormat::Anthropic);
        assert_eq!(format_for_npm("@ai-sdk/openai"), ApiFormat::Responses);
        assert_eq!(format_for_npm("@ai-sdk/google"), ApiFormat::Gemini);
        assert_eq!(format_for_npm("@ai-sdk/mistral"), ApiFormat::Mistral);
        assert_eq!(format_for_npm("@ai-sdk/amazon-bedrock"), ApiFormat::Bedrock);
        assert_eq!(format_for_npm("@ai-sdk/openai-compatible"), ApiFormat::Chat);
        assert_eq!(format_for_npm(""), ApiFormat::Chat);
    }

    #[test]
    fn list_addresses_need_https_a_host_name_and_no_placeholders() {
        assert_eq!(
            trusted_address("https://api.example.com/v1"),
            Some("https://api.example.com/v1".to_owned())
        );
        for bad in [
            "http://api.example.com/v1",
            "https://user:pass@api.example.com/v1",
            "https://user@api.example.com/v1",
            "https://@api.example.com/v1",
            "https://127.0.0.1/v1",
            "https://[::1]/v1",
            "https://localhost/v1",
            "https://sub.localhost/v1",
            "https://${REGION}.example.com/v1",
            "https:///v1",
        ] {
            assert_eq!(trusted_address(bad), None, "{bad}");
        }
    }

    #[test]
    fn api_formats_serialize_as_snake_case() {
        let text = serde_json::to_string(&ApiFormat::Responses).unwrap_or_default();
        assert_eq!(text, "\"responses\"");
        let text = serde_json::to_string(&ApiFormat::Bedrock).unwrap_or_default();
        assert_eq!(text, "\"bedrock\"");
    }
}
