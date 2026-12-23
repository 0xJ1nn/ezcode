//! Tells a conversation that is too long for the model from other failures, by the provider's words.
//!
//! The phrases follow `packages/ai/src/utils/overflow.ts` of pi (<https://github.com/earendil-works/pi>), commit
//! `e2e8a4fb23c73d2be490dc6b70d1fdf654e7cafd`, MIT license. See `docs/third-party.md`.

/// What providers say, in lower case.
const TOO_LONG: [&str; 26] = [
    "prompt is too long",                     // Anthropic
    "prompt too long",                        // z.ai, Ollama
    "prompt exceeds max length",              // z.ai
    "request_too_large",                      // Anthropic
    "(http 413)",                             // any provider, by the status alone
    "decoded body exceeds",                   // OpenCode Go
    "input is too long for requested model",  // Bedrock
    "exceeds the context window",             // OpenAI
    "maximum context length",                 // OpenRouter, Mistral, DeepSeek, LiteLLM
    "context window exceeded",                // LiteLLM
    "input token count",                      // Gemini
    "maximum prompt length is",               // xAI
    "reduce the length of the messages",      // Groq
    "maximum allowed input length",           // OpenRouter
    "longer than the model's context length", // Together
    "prompt token count of",                  // GitHub Copilot
    "available context size",                 // llama.cpp
    "greater than the context length",        // LM Studio
    "context window exceeds limit",           // MiniMax
    "exceeded model token limit",             // Kimi
    "the configured context size is",         // DS4
    "context_window_exceeded",                // z.ai
    "range of input length should be",        // Qwen
    "context_length_exceeded",
    "context length exceeded",
    "too many tokens",
];

/// What a provider that is only busy says, sometimes with the same words.
const BUSY: [&str; 4] = ["rate limit", "too many requests", "throttl", "service unavailable"];

/// Whether a request failed because the conversation is longer than the model can read.
pub fn is_too_long(message: &str) -> bool {
    let message = message.to_lowercase();
    let says = |phrases: &[&str]| phrases.iter().any(|phrase| message.contains(phrase));
    says(&TOO_LONG) && !says(&BUSY)
}

#[cfg(test)]
mod tests {
    use super::is_too_long;

    #[test]
    fn a_conversation_that_is_too_long_is_told_from_other_failures() {
        for message in [
            "anthropic failed or refused the request (HTTP 400): prompt is too long: 213462 tokens > 200000 maximum",
            "openai: Your input exceeds the context window of this model",
            "google: The input token count (1196265) exceeds the maximum number of tokens allowed (1048575)",
            "deepseek: This model's maximum context length is 131072 tokens. However, you requested 140000 tokens",
            "groq: Please reduce the length of the messages or completion",
            "ollama: prompt too long; exceeded max context length by 12 tokens",
            "copilot failed or refused the request (HTTP 413)",
        ] {
            assert!(is_too_long(message), "{message}");
        }
        for message in [
            "bedrock: ThrottlingException: Too many tokens, please wait before trying again.",
            "openai is rate limiting requests (HTTP 429)",
            "anthropic failed or refused the request (HTTP 400): no such model",
            "the connection was lost",
        ] {
            assert!(!is_too_long(message), "{message}");
        }
    }
}
