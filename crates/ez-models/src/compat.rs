//! Per-provider wire compatibility: thinking fields, output limits, roles and reasoning replay.
//!
//! The detection follows pi's `packages/ai/src/api/openai-completions.ts` (commit
//! 14b2f72c509293ca8dc9f947a4a5a5ef7cfbfc7c, MIT, Copyright (c) Earendil Inc. See
//! `docs/third-party.md`), with provider profiles from Hermes and OpenCode where they differ.

use serde_json::Value;

use crate::effort::Thinks;
use crate::provider::Request;
/// How a Chat Completions server names the longest reply it may write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaxTokensField {
    /// The older `max_tokens` field most OpenAI-compatible servers accept.
    MaxTokens,
    /// The newer `max_completion_tokens` field OpenAI uses.
    MaxCompletionTokens,
}

impl MaxTokensField {
    /// The JSON key the server reads.
    pub const fn key(self) -> &'static str {
        match self {
            Self::MaxTokens => "max_tokens",
            Self::MaxCompletionTokens => "max_completion_tokens",
        }
    }
}

/// The shape of the thinking controls a Chat Completions provider accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThinkingFormat {
    /// OpenAI and OpenAI-compatible servers: `reasoning_effort`.
    OpenAi,
    /// OpenRouter's nested `reasoning` object.
    OpenRouter,
    /// DeepSeek's `thinking` toggle beside `reasoning_effort`.
    DeepSeek,
    /// Z.AI's `thinking` toggle beside `reasoning_effort`.
    Zai,
    /// Moonshot's `thinking` toggle or `reasoning_effort`, never both.
    Moonshot,
    /// Alibaba's `enable_thinking` toggle.
    Qwen,
    /// Together's `reasoning.enabled` toggle.
    Together,
    /// Cloudflare Workers AI's chat-template toggles.
    CloudflareWorkers,
    /// Providers that reject reasoning fields on this route.
    Omit,
}

/// How tool-call identifiers are rewritten before they go back to a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolIdStyle {
    /// OpenAI Chat Completions and compatible servers: pipe-separated and overlong ids are shortened.
    Standard,
    /// Mistral: exactly nine ASCII alphanumeric characters.
    Mistral,
}

/// What one provider expects from a Chat Completions request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compat {
    /// Which output-limit field the server reads.
    pub max_tokens_field: MaxTokensField,
    /// Which thinking shape the server accepts.
    pub thinking: ThinkingFormat,
    /// Whether the provider takes a reasoning effort level at all.
    pub reasoning_effort: bool,
    /// Whether the provider is OpenAI's own API, which takes the developer role.
    pub developer_role: bool,
    /// Whether the provider accepts `reasoning_effort: "none"` for an off effort.
    pub off_sends_none: bool,
    /// Whether to request token usage in the final stream chunk.
    pub include_stream_usage: bool,
    /// Whether assistant messages need a `reasoning_content` field on replay.
    pub requires_reasoning_content: bool,
    /// How tool-call identifiers are rewritten.
    pub tool_ids: ToolIdStyle,
    /// Whether the route accepts reasoning replay fields such as `reasoning_content`.
    pub reasoning_fields: bool,
}

struct Flags {
    openai: bool,
    azure: bool,
    openrouter: bool,
    deepseek: bool,
    zai: bool,
    moonshot: bool,
    qwen: bool,
    together: bool,
    cloudflare_workers: bool,
    cloudflare_gateway: bool,
    nvidia: bool,
    cerebras: bool,
    xai: bool,
    mistral: bool,
    groq: bool,
    sambanova: bool,
    native_gemini: bool,
    chutes: bool,
    ant_ling: bool,
}

impl Flags {
    fn detect(provider: &str, base: &str) -> Self {
        let host = |expected: &str| host_matches(base, expected);
        let named = |names: &[&str]| names.contains(&provider);
        let starts = |prefixes: &[&str]| prefixes.iter().any(|prefix| provider.starts_with(prefix));
        Self {
            openai: provider == "openai" || host("api.openai.com"),
            azure: starts(&["azure"]) || host("openai.azure.com") || host("azure.com"),
            openrouter: provider == "openrouter" || host("openrouter.ai"),
            deepseek: provider == "deepseek" || host("deepseek.com"),
            zai: named(&["zai", "zhipu", "glm", "z-ai"])
                || starts(&["zai-"])
                || host("api.z.ai")
                || host("open.bigmodel.cn")
                || host("bigmodel.cn"),
            moonshot: starts(&["kimi", "moonshot"])
                || host("moonshot.ai")
                || host("moonshot.cn")
                || host("kimi.com")
                || host("kimi.ai"),
            qwen: named(&["alibaba", "dashscope", "qwen", "alibaba-cloud"])
                || starts(&["alibaba-", "qwen-"])
                || host("dashscope-intl.aliyuncs.com")
                || host("dashscope.aliyuncs.com")
                || host("qwencloudapi.com")
                || host("qianwenaiapi.com"),
            together: named(&["together", "togetherai"]) || host("api.together.ai") || host("api.together.xyz"),
            cloudflare_workers: provider == "cloudflare-workers-ai"
                || (host("api.cloudflare.com") && base.contains("/ai")),
            cloudflare_gateway: provider == "cloudflare-ai-gateway" || host("gateway.ai.cloudflare.com"),
            nvidia: provider == "nvidia" || host("integrate.api.nvidia.com"),
            cerebras: provider == "cerebras" || host("api.cerebras.ai"),
            xai: provider == "xai" || starts(&["xai-"]) || host("api.x.ai") || host("grok.com"),
            mistral: provider == "mistral" || host("api.mistral.ai") || host("mistral.ai"),
            groq: provider == "groq" || host("api.groq.com"),
            sambanova: provider == "sambanova" || host("sambanova.ai"),
            native_gemini: named(&["gemini", "google"])
                && (base.is_empty() || host("generativelanguage.googleapis.com"))
                && !base.contains("/openai"),
            chutes: host("chutes.ai"),
            ant_ling: provider == "ant-ling" || host("api.ant-ling.com"),
        }
    }

    fn thinking(&self) -> ThinkingFormat {
        if self.openrouter {
            ThinkingFormat::OpenRouter
        } else if self.deepseek {
            ThinkingFormat::DeepSeek
        } else if self.zai {
            ThinkingFormat::Zai
        } else if self.moonshot {
            ThinkingFormat::Moonshot
        } else if self.qwen {
            ThinkingFormat::Qwen
        } else if self.together {
            ThinkingFormat::Together
        } else if self.cloudflare_workers {
            ThinkingFormat::CloudflareWorkers
        } else if self.cloudflare_gateway || self.nvidia || self.cerebras || self.xai || self.ant_ling {
            ThinkingFormat::Omit
        } else {
            ThinkingFormat::OpenAi
        }
    }
}

impl Compat {
    /// Detects the compatibility profile for `provider` at `base_url`.
    pub fn for_chat(provider: &str, base_url: &str) -> Self {
        let provider = provider.trim().to_ascii_lowercase();
        let base = base_url.trim().to_ascii_lowercase();
        let flags = Flags::detect(&provider, &base);
        let thinking = flags.thinking();
        let use_max_tokens = flags.deepseek
            || flags.zai
            || flags.moonshot
            || flags.together
            || flags.nvidia
            || flags.cloudflare_gateway
            || flags.chutes
            || flags.ant_ling
            || flags.mistral;
        Self {
            max_tokens_field: if use_max_tokens {
                MaxTokensField::MaxTokens
            } else {
                MaxTokensField::MaxCompletionTokens
            },
            thinking,
            reasoning_effort: matches!(
                thinking,
                ThinkingFormat::OpenAi
                    | ThinkingFormat::OpenRouter
                    | ThinkingFormat::DeepSeek
                    | ThinkingFormat::Zai
                    | ThinkingFormat::Moonshot
                    | ThinkingFormat::Qwen
            ),
            developer_role: flags.openai,
            off_sends_none: flags.openai || flags.azure || flags.mistral,
            include_stream_usage: !flags.mistral && !flags.native_gemini,
            requires_reasoning_content: flags.deepseek || flags.moonshot,
            tool_ids: if flags.mistral {
                ToolIdStyle::Mistral
            } else {
                ToolIdStyle::Standard
            },
            reasoning_fields: !(flags.mistral || flags.groq || flags.cerebras || flags.sambanova),
        }
    }

    /// The JSON key for the longest reply the model may write.
    pub const fn max_tokens_key(&self) -> &'static str {
        self.max_tokens_field.key()
    }

    /// Builds the Chat Completions request body for `request`.
    pub fn chat_body(&self, request: &Request) -> Value {
        crate::chat_request::request_body(request, self)
    }

    /// Rewrites a tool-call identifier for this provider, stably.
    pub fn normalize_tool_id(&self, id: &str) -> String {
        match self.tool_ids {
            ToolIdStyle::Standard => standard_tool_id(id),
            ToolIdStyle::Mistral => mistral_tool_id(id),
        }
    }
}

/// Rewrites a Chat Completions tool-call id: pipe-separated ids become one safe name and long
/// ids are shortened with a stable hash, so calls and results stay paired.
pub fn standard_tool_id(id: &str) -> String {
    if let Some((call, item)) = id.split_once('|') {
        let call = sanitize_id_part(call);
        let item = sanitize_id_part(item);
        let combined = if item.is_empty() {
            call
        } else {
            format!("{call}_{item}")
        };
        return fit_tool_id(&combined, id);
    }
    if id.len() <= 40 {
        return id.to_owned();
    }
    fit_tool_id(&sanitize_id_part(id), id)
}
fn sanitize_id_part(part: &str) -> String {
    part.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}
fn fit_tool_id(combined: &str, original: &str) -> String {
    if combined.len() <= 40 {
        return combined.to_owned();
    }
    let hash = short_hash(original);
    let keep = 40_usize.saturating_sub(hash.len() + 1);
    let prefix: String = combined.chars().take(keep).collect();
    format!("{prefix}_{hash}")
}
/// Deterministically maps any identifier to exactly nine ASCII alphanumeric characters.
pub fn mistral_tool_id(id: &str) -> String {
    let clean: String = id.chars().filter(char::is_ascii_alphanumeric).collect();
    if clean.len() == 9 {
        return clean;
    }
    const ALPHANUM: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let mut out = String::with_capacity(9);
    for _ in 0..9 {
        let idx = (hash as usize) % ALPHANUM.len();
        out.push(ALPHANUM[idx] as char);
        hash = hash.rotate_right(7).wrapping_add(0x9e37_79b9_7f4a_7c15);
    }
    out
}
fn short_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let folded = (hash ^ (hash >> 32)) as u32;
    format!("{folded:08x}")
}
/// Whether OpenAI's developer role is appropriate for `model` on this request.
pub fn is_reasoning_model(model: &str, thinks: &Thinks) -> bool {
    if !thinks.levels.is_empty() || thinks.budget || thinks.can_stop {
        return true;
    }
    let lower = model.to_ascii_lowercase();
    let short = lower.rsplit('/').next().unwrap_or(&lower);
    ["gpt-5", "gpt-6", "codex", "o1", "o3", "o4"]
        .iter()
        .any(|prefix| short.starts_with(prefix))
}

/// Whether a model is known to reject an explicit off switch for Anthropic thinking.
pub fn anthropic_requires_thinking(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    if lower.contains("kimi") || lower.contains("moonshot") {
        return true;
    }
    if !lower.contains("claude") {
        return false;
    }
    if lower.contains("fable") || lower.contains("mythos") {
        return true;
    }
    claude_version(&lower).is_some_and(|(major, minor)| major > 4 || (major == 4 && minor >= 6))
}

/// Whether an Anthropic model routed through an aggregator rejects any disable form.
pub fn anthropic_reasoning_is_mandatory(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    if !(lower.contains("claude") || lower.starts_with("anthropic/")) {
        return false;
    }
    const OPTIONAL: [&str; 15] = [
        "claude-3",
        "claude-opus-4-0",
        "claude-opus-4.0",
        "claude-opus-4-1",
        "claude-opus-4.1",
        "claude-sonnet-4-0",
        "claude-sonnet-4.0",
        "claude-opus-4-2025",
        "claude-sonnet-4-2025",
        "claude-opus-4-5",
        "claude-opus-4.5",
        "claude-sonnet-4-5",
        "claude-sonnet-4.5",
        "claude-haiku-4-5",
        "claude-haiku-4.5",
    ];
    !OPTIONAL.iter().any(|part| lower.contains(part))
}

/// Whether `model` is known to reject disabling thinking on OpenAI-compatible responses.
pub fn model_requires_thinking(model: &str) -> bool {
    if anthropic_reasoning_is_mandatory(model) {
        return true;
    }
    let lower = model.to_ascii_lowercase();
    let short = lower.rsplit('/').next().unwrap_or(&lower);
    short == "gpt-5"
        || short.starts_with("gpt-5-")
        || (short.starts_with("gpt-5") && short.ends_with("-pro"))
        || (short.starts_with("gpt-6")
            && !short.starts_with("gpt-6-sol")
            && !short.starts_with("gpt-6-luna")
            && !short.starts_with("gpt-6.1-terra"))
}

fn claude_version(lower: &str) -> Option<(u32, u32)> {
    let normalized = lower.replace('.', "-");
    let rest = normalized.split("claude-").nth(1)?;
    let tokens: Vec<&str> = rest.split('-').filter(|part| !part.is_empty()).collect();
    let first = tokens.first()?;
    let at = usize::from(!first.chars().all(|ch| ch.is_ascii_digit()));
    let major = tokens.get(at)?.parse::<u32>().ok()?;
    let minor = tokens
        .get(at + 1)
        .filter(|part| part.len() <= 2)
        .and_then(|part| part.parse::<u32>().ok())
        .unwrap_or(0);
    Some((major, minor))
}
fn host_matches(base: &str, expected: &str) -> bool {
    let base = base.trim();
    if let Ok(url) = reqwest::Url::parse(base)
        && let Some(host) = url.host_str()
    {
        let host = host.trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase();
        let expected = expected.to_ascii_lowercase();
        return host == expected || host.ends_with(&format!(".{expected}"));
    }
    let lower = base.to_ascii_lowercase();
    lower.contains(expected)
}
