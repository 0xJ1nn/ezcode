//! Who requests say they are, and the headers that keep one conversation on one backend.

use reqwest::RequestBuilder;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, USER_AGENT};

/// The harness name providers see in attribution headers.
pub(crate) const HARNESS: &str = "ezcode";
/// How every request names this client. Providers refuse a generic HTTP-library name.
pub(crate) const USER_AGENT_VALUE: &str = concat!(
    "ezcode/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/0xJ1nn/ezcode)"
);
const VERSION: &str = concat!("ezcode/", env!("CARGO_PKG_VERSION"));
const TITLE: &str = "ezCODE";
const HOME: &str = "https://get-ezcode.pages.dev";
const CATEGORY: &str = "cli-agent";

const HTTP_REFERER: HeaderName = HeaderName::from_static("http-referer");
const X_TITLE: HeaderName = HeaderName::from_static("x-title");
const X_SESSION_ID: HeaderName = HeaderName::from_static("x-session-id");
const X_OPENROUTER_TITLE: HeaderName = HeaderName::from_static("x-openrouter-title");
const X_OPENROUTER_CATEGORIES: HeaderName = HeaderName::from_static("x-openrouter-categories");
const OPENCODE_SESSION: HeaderName = HeaderName::from_static("x-opencode-session");
const OPENCODE_CLIENT: HeaderName = HeaderName::from_static("x-opencode-client");
const X_GOOG_API_CLIENT: HeaderName = HeaderName::from_static("x-goog-api-client");
const X_BILLING_INVOKE_ORIGIN: HeaderName = HeaderName::from_static("x-billing-invoke-origin");
const X_CEREBRAS_INTEGRATION: HeaderName = HeaderName::from_static("x-cerebras-3rd-party-integration");
const COMMANDCODE_SESSION: HeaderName = HeaderName::from_static("commandcode-session-id");
const X_KILOCODE_VERSION: HeaderName = HeaderName::from_static("x-kilocode-version");
const X_KILOCODE_TASK_ID: HeaderName = HeaderName::from_static("x-kilocode-taskid");
const X_SOURCE: HeaderName = HeaderName::from_static("x-source");
const X_GROK_CONV_ID: HeaderName = HeaderName::from_static("x-grok-conv-id");
const X_CLIENT_NAME: HeaderName = HeaderName::from_static("x-client-name");

/// The `User-Agent` of every request.
pub(crate) fn user_agent() -> &'static str {
    USER_AGENT_VALUE
}

/// Adds the identity headers providers document, and the session headers that route a conversation.
pub(crate) fn apply(builder: RequestBuilder, provider: &str, base_url: &str, session_id: &str) -> RequestBuilder {
    let mut headers = HeaderMap::new();
    identity_headers(&mut headers, provider, base_url);
    session_headers(&mut headers, provider, base_url, session_id);
    builder.header(USER_AGENT, USER_AGENT_VALUE).headers(headers)
}

fn identity_headers(headers: &mut HeaderMap, provider: &str, base_url: &str) {
    if is_opencode(provider, base_url) {
        attribution(headers);
        headers.insert(OPENCODE_CLIENT, HeaderValue::from_static(HARNESS));
    }
    if is_openrouter(provider, base_url) {
        headers.insert(HTTP_REFERER, HeaderValue::from_static(HOME));
        headers.insert(X_OPENROUTER_TITLE, HeaderValue::from_static(TITLE));
        headers.insert(X_OPENROUTER_CATEGORIES, HeaderValue::from_static(CATEGORY));
    }
    if is_vercel(provider, base_url) || is_fireworks(provider, base_url) || is_zenmux(provider, base_url) {
        attribution(headers);
    }
    if is_kimi(provider, base_url) {
        attribution(headers);
    }
    if is_nvidia(provider, base_url) {
        attribution(headers);
        headers.insert(X_BILLING_INVOKE_ORIGIN, HeaderValue::from_static(TITLE));
    }
    if is_google(provider, base_url) {
        headers.insert(X_GOOG_API_CLIENT, HeaderValue::from_static(VERSION));
    }
    if is_kilo(provider, base_url) {
        attribution(headers);
        headers.insert(X_KILOCODE_VERSION, HeaderValue::from_static(VERSION));
    }
    if is_llmgateway(provider, base_url) {
        attribution(headers);
        headers.insert(X_SOURCE, HeaderValue::from_static(HARNESS));
    }
    if is_cerebras(provider, base_url) {
        headers.insert(X_CEREBRAS_INTEGRATION, HeaderValue::from_static(HARNESS));
    }
    if is_cohere(provider, base_url) {
        headers.insert(X_CLIENT_NAME, HeaderValue::from_static(HARNESS));
    }
}

fn session_headers(headers: &mut HeaderMap, provider: &str, base_url: &str, session_id: &str) {
    if is_commandcode(provider, base_url)
        && let Some(value) = commandcode_session(session_id)
    {
        headers.insert(COMMANDCODE_SESSION, value);
    }
    let Some(value) = session(session_id) else {
        return;
    };
    if is_opencode(provider, base_url) {
        headers.insert(OPENCODE_SESSION, value.clone());
    }
    if is_openrouter(provider, base_url) || is_llmgateway(provider, base_url) {
        headers.insert(X_SESSION_ID, value.clone());
    }
    if is_kilo(provider, base_url) {
        headers.insert(X_KILOCODE_TASK_ID, value.clone());
    }
    if is_xai(provider, base_url) {
        headers.insert(X_GROK_CONV_ID, value);
    }
}

/// The attribution headers OpenRouter, Vercel AI Gateway, Fireworks, OpenCode, Kimi and ZenMux share.
fn attribution(headers: &mut HeaderMap) {
    headers.insert(HTTP_REFERER, HeaderValue::from_static(HOME));
    headers.insert(X_TITLE, HeaderValue::from_static(TITLE));
}

fn session(session_id: &str) -> Option<HeaderValue> {
    if session_id.is_empty() {
        return None;
    }
    HeaderValue::from_str(session_id).ok()
}

/// CommandCode accepts printable ASCII up to 256 characters; any other id becomes a stable hash.
fn commandcode_session(raw: &str) -> Option<HeaderValue> {
    if raw.is_empty() {
        return None;
    }
    let valid = raw.len() <= 256 && raw == raw.trim() && raw.bytes().all(|byte| (0x20..=0x7e).contains(&byte));
    let text = if valid {
        raw.to_owned()
    } else {
        format!(
            "sid-{:016x}{:016x}",
            fnv(raw.as_bytes(), 0xcbf2_9ce4_8422_2325),
            fnv(raw.as_bytes(), 0x9e37_79b9_7f4a_7c15)
        )
    };
    HeaderValue::from_str(&text).ok()
}

fn fnv(bytes: &[u8], mut hash: u64) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// OpenCode and OpenCode Go, or any server pointing at `opencode.ai`.
fn is_opencode(provider: &str, base_url: &str) -> bool {
    provider == "opencode" || provider.starts_with("opencode-") || host_is(base_url, "opencode.ai")
}

/// OpenRouter, or any server pointing at `openrouter.ai`.
fn is_openrouter(provider: &str, base_url: &str) -> bool {
    provider == "openrouter" || host_is(base_url, "openrouter.ai")
}

/// Vercel AI Gateway, or any server pointing at `ai-gateway.vercel.sh`.
fn is_vercel(provider: &str, base_url: &str) -> bool {
    provider == "vercel" || host_is(base_url, "ai-gateway.vercel.sh")
}

/// Fireworks AI, or any server pointing at `fireworks.ai`.
fn is_fireworks(provider: &str, base_url: &str) -> bool {
    matches!(provider, "fireworks" | "fireworks-ai") || host_is(base_url, "fireworks.ai")
}

/// ZenMux, or any server pointing at `zenmux.ai`.
fn is_zenmux(provider: &str, base_url: &str) -> bool {
    provider == "zenmux" || host_is(base_url, "zenmux.ai")
}

/// Kimi, Moonshot or their coding-plan endpoints.
fn is_kimi(provider: &str, base_url: &str) -> bool {
    provider.starts_with("kimi")
        || provider.starts_with("moonshot")
        || ["kimi.com", "kimi.ai", "moonshot.ai", "moonshot.cn"]
            .iter()
            .any(|host| host_is(base_url, host))
}

/// NVIDIA Endpoints, or any server pointing at `integrate.api.nvidia.com`.
fn is_nvidia(provider: &str, base_url: &str) -> bool {
    provider == "nvidia" || host_is(base_url, "integrate.api.nvidia.com")
}

/// Google Gemini, or any Google API host.
fn is_google(provider: &str, base_url: &str) -> bool {
    matches!(provider, "google" | "gemini") || host_is(base_url, "googleapis.com")
}

/// Kilo Gateway, or any server pointing at `kilo.ai`.
fn is_kilo(provider: &str, base_url: &str) -> bool {
    matches!(provider, "kilo" | "kilocode") || provider.starts_with("kilocode-") || host_is(base_url, "kilo.ai")
}

/// LLM Gateway, or any server pointing at `llmgateway.io`.
fn is_llmgateway(provider: &str, base_url: &str) -> bool {
    provider.starts_with("llmgateway") || host_is(base_url, "llmgateway.io")
}

/// Cerebras, or any server pointing at `cerebras.ai`.
fn is_cerebras(provider: &str, base_url: &str) -> bool {
    provider == "cerebras" || host_is(base_url, "cerebras.ai")
}

/// CommandCode, or any server pointing at `commandcode.ai`.
fn is_commandcode(provider: &str, base_url: &str) -> bool {
    provider == "commandcode" || provider.starts_with("commandcode-") || host_is(base_url, "commandcode.ai")
}

/// xAI and Grok, or any server pointing at `x.ai` or `grok.com`.
fn is_xai(provider: &str, base_url: &str) -> bool {
    provider == "xai" || provider.starts_with("xai-") || host_is(base_url, "x.ai") || host_is(base_url, "grok.com")
}

/// Cohere, or any server pointing at `cohere.ai` or `cohere.com`.
fn is_cohere(provider: &str, base_url: &str) -> bool {
    provider == "cohere" || host_is(base_url, "cohere.ai") || host_is(base_url, "cohere.com")
}

fn host_is(base_url: &str, expected: &str) -> bool {
    let Some(host) = reqwest::Url::parse(base_url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
    else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == expected || host.ends_with(&format!(".{expected}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderMap;

    fn headers(provider: &str, base_url: &str, session_id: &str) -> Option<HeaderMap> {
        apply(
            reqwest::Client::new().get("https://example.test/v1"),
            provider,
            base_url,
            session_id,
        )
        .build()
        .ok()
        .map(|request| request.headers().clone())
    }

    fn text(headers: &Option<HeaderMap>, name: HeaderName) -> Option<String> {
        headers.as_ref()?.get(name)?.to_str().ok().map(str::to_owned)
    }

    fn has(headers: &Option<HeaderMap>, name: HeaderName) -> bool {
        text(headers, name).is_some()
    }

    #[test]
    fn opencode_requests_keep_their_conversation_and_client() {
        for (provider, base_url) in [
            ("opencode", "https://api.example.test/v1"),
            ("opencode-go", "https://api.example.test/v1"),
            ("opencode-free", "https://api.example.test/v1"),
            ("custom", "https://opencode.ai/inference/go/openai/v1"),
            ("custom", "https://sub.opencode.ai/v1"),
        ] {
            let request = headers(provider, base_url, "s-42");
            assert_eq!(text(&request, OPENCODE_SESSION).as_deref(), Some("s-42"), "{provider}");
            assert_eq!(text(&request, OPENCODE_CLIENT).as_deref(), Some(HARNESS), "{provider}");
            assert_eq!(text(&request, HTTP_REFERER).as_deref(), Some(HOME), "{provider}");
            assert_eq!(text(&request, X_TITLE).as_deref(), Some(TITLE), "{provider}");
            assert_eq!(
                text(&request, USER_AGENT).as_deref(),
                Some(USER_AGENT_VALUE),
                "{provider}"
            );
        }
    }

    #[test]
    fn documented_provider_attribution_headers_are_sent() {
        let router = headers("openrouter", "https://api.example.test/v1", "s-42");
        assert_eq!(text(&router, X_SESSION_ID).as_deref(), Some("s-42"));
        assert_eq!(text(&router, HTTP_REFERER).as_deref(), Some(HOME));
        assert_eq!(text(&router, X_OPENROUTER_TITLE).as_deref(), Some(TITLE));
        assert_eq!(text(&router, X_OPENROUTER_CATEGORIES).as_deref(), Some(CATEGORY));
        assert!(!has(&router, OPENCODE_SESSION));

        for (provider, base_url) in [
            ("vercel", "https://api.example.test/v1"),
            ("fireworks-ai", "https://api.example.test/v1"),
            ("zenmux", "https://api.example.test/v1"),
            ("kimi-coding", "https://api.example.test/v1"),
            ("moonshotai", "https://api.example.test/v1"),
            ("custom", "https://ai-gateway.vercel.sh/v1"),
            ("custom", "https://api.fireworks.ai/inference/v1"),
            ("custom", "https://zenmux.ai/api/v1"),
            ("custom", "https://api.kimi.com/coding/v1"),
        ] {
            let request = headers(provider, base_url, "s-42");
            assert_eq!(text(&request, HTTP_REFERER).as_deref(), Some(HOME), "{provider}");
            assert_eq!(text(&request, X_TITLE).as_deref(), Some(TITLE), "{provider}");
        }

        let google = headers("custom", "https://generativelanguage.googleapis.com", "s-42");
        assert_eq!(text(&google, X_GOOG_API_CLIENT).as_deref(), Some(VERSION));

        let nvidia = headers("custom", "https://integrate.api.nvidia.com/v1", "s-42");
        assert_eq!(text(&nvidia, X_BILLING_INVOKE_ORIGIN).as_deref(), Some(TITLE));
        assert_eq!(text(&nvidia, HTTP_REFERER).as_deref(), Some(HOME));

        let cerebras = headers("custom", "https://api.cerebras.ai/v1", "s-42");
        assert_eq!(text(&cerebras, X_CEREBRAS_INTEGRATION).as_deref(), Some(HARNESS));

        let commandcode = headers("custom", "https://api.commandcode.ai/provider/v1", "s-42");
        assert_eq!(text(&commandcode, COMMANDCODE_SESSION).as_deref(), Some("s-42"));

        let kilo = headers("custom", "https://api.kilo.ai/api/gateway", "s-42");
        assert_eq!(text(&kilo, X_KILOCODE_VERSION).as_deref(), Some(VERSION));
        assert_eq!(text(&kilo, X_KILOCODE_TASK_ID).as_deref(), Some("s-42"));
        assert_eq!(text(&kilo, HTTP_REFERER).as_deref(), Some(HOME));

        let gateway = headers("custom", "https://api.llmgateway.io/v1", "s-42");
        assert_eq!(text(&gateway, X_SOURCE).as_deref(), Some(HARNESS));
        assert_eq!(text(&gateway, X_SESSION_ID).as_deref(), Some("s-42"));

        let xai = headers("custom", "https://api.x.ai/v1", "s-42");
        assert_eq!(text(&xai, X_GROK_CONV_ID).as_deref(), Some("s-42"));

        let cohere = headers("custom", "https://api.cohere.ai/compatibility/v1", "s-42");
        assert_eq!(text(&cohere, X_CLIENT_NAME).as_deref(), Some(HARNESS));

        for (provider, base_url) in [
            ("openai", "https://api.openai.com/v1"),
            ("anthropic", "https://api.anthropic.com/v1"),
            ("custom", "https://api.example.test/v1"),
            ("notopencode.ai.example", "https://api.example.test/v1"),
        ] {
            let request = headers(provider, base_url, "s-42");
            assert!(!has(&request, OPENCODE_SESSION), "{provider}");
            assert!(!has(&request, X_SESSION_ID), "{provider}");
            assert!(!has(&request, HTTP_REFERER), "{provider}");
            assert_eq!(
                text(&request, USER_AGENT).as_deref(),
                Some(USER_AGENT_VALUE),
                "{provider}"
            );
        }
    }

    #[test]
    fn commandcode_session_names_are_kept_printable_or_hashed_stably() {
        let normal = headers("commandcode", "https://api.commandcode.ai/provider/v1", "conv-1");
        assert_eq!(text(&normal, COMMANDCODE_SESSION).as_deref(), Some("conv-1"));
        let spaced = headers("commandcode", "https://api.commandcode.ai/provider/v1", " conv-1 ");
        let first = text(&spaced, COMMANDCODE_SESSION);
        let again = text(
            &headers("commandcode", "https://api.commandcode.ai/provider/v1", " conv-1 "),
            COMMANDCODE_SESSION,
        );
        assert!(first.as_deref().is_some_and(|name| name.starts_with("sid-")));
        assert_eq!(first, again);
        let long = "a".repeat(257);
        let hashed = text(
            &headers("commandcode", "https://api.commandcode.ai/provider/v1", &long),
            COMMANDCODE_SESSION,
        );
        assert!(hashed.as_deref().is_some_and(|name| name.starts_with("sid-")));
    }

    #[test]
    fn an_empty_or_unusable_session_still_sends_the_client_identity() {
        for session in ["", "line\nbreak"] {
            let request = headers("opencode", "https://opencode.ai/v1", session);
            assert!(!has(&request, OPENCODE_SESSION));
            assert_eq!(text(&request, OPENCODE_CLIENT).as_deref(), Some(HARNESS));
            assert_eq!(text(&request, USER_AGENT).as_deref(), Some(USER_AGENT_VALUE));
        }
    }
}
