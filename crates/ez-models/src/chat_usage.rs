//! What a Chat Completions reply cost, read from the usage its provider reports.
//!
//! Ported from pi's `packages/ai/src/api/openai-completions.ts` (commit 14b2f72c509293ca8dc9f947a4a5a5ef7cfbfc7c), MIT, Copyright (c) Earendil Inc. See `docs/third-party.md`.

use ez_protocol::TokenUsage;
use serde_json::Value;

/// Reads a `usage` object; a count the provider leaves out is zero.
pub(crate) fn read_usage(usage: &Value) -> TokenUsage {
    let count = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    // OpenAI, DeepSeek and Kimi place cache reads in different fields; the first present wins.
    let cache_read = usage
        .get("prompt_tokens_details")
        .and_then(|details| details.get("cached_tokens"))
        .or_else(|| usage.get("prompt_cache_hit_tokens"))
        .or_else(|| usage.get("cached_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    TokenUsage {
        // The cached part is reported apart, as pi reports it, so a turn is not counted twice.
        input_tokens: count("prompt_tokens").saturating_sub(cache_read),
        output_tokens: count("completion_tokens"),
        cache_read_tokens: cache_read,
        cache_write_tokens: 0,
    }
}
