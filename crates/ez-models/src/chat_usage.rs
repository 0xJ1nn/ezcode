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
    let cache_write = usage
        .get("prompt_tokens_details")
        .and_then(|details| details.get("cache_write_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    TokenUsage {
        // The cached part is reported apart, as pi reports it, so a turn is not counted twice.
        input_tokens: count("prompt_tokens").saturating_sub(cache_read),
        output_tokens: count("completion_tokens"),
        cache_read_tokens: cache_read,
        cache_write_tokens: cache_write,
    }
}

#[cfg(test)]
mod tests {
    use super::read_usage;
    use crate::catalog::ModelEntry;
    use crate::effort::Thinks;
    use ez_protocol::TokenUsage;
    use serde_json::json;

    #[test]
    fn cache_writes_are_read_and_priced_once() {
        let entry = ModelEntry {
            provider: "openrouter".to_owned(),
            id: "m".to_owned(),
            label: "M".to_owned(),
            address: None,
            format: None,
            context_window: 100_000,
            input_per_million: Some(4.0),
            output_per_million: Some(20.0),
            cache_read_per_million: Some(0.2),
            cache_write_per_million: Some(5.0),
            local: false,
            supports_tools: true,
            max_input: None,
            reads_images: None,
            max_output: None,
            thinks: Thinks::default(),
            released: None,
        };
        let counted = read_usage(&json!({
            "prompt_tokens": 1_000,
            "completion_tokens": 100,
            "prompt_tokens_details": { "cached_tokens": 200, "cache_write_tokens": 300 }
        }));
        assert_eq!(
            counted,
            TokenUsage {
                input_tokens: 800,
                output_tokens: 100,
                cache_read_tokens: 200,
                cache_write_tokens: 300,
            }
        );
        let cost = entry.cost_usd(counted);
        let expected = (500.0 * 4.0 + 300.0 * 5.0 + 200.0 * 0.2 + 100.0 * 20.0) / 1_000_000.0;
        assert!(cost.is_some_and(|cost| (cost - expected).abs() < 1e-12), "{cost:?}");

        let apart = read_usage(&json!({
            "prompt_tokens": 1_000,
            "completion_tokens": 100,
            "cache_creation_input_tokens": 300,
            "cache_write_tokens": 300
        }));
        assert_eq!(
            apart,
            TokenUsage {
                input_tokens: 1_000,
                output_tokens: 100,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
            }
        );
        let cost = entry.cost_usd(apart);
        let expected = (1_000.0 * 4.0 + 100.0 * 20.0) / 1_000_000.0;
        assert!(cost.is_some_and(|cost| (cost - expected).abs() < 1e-12), "{cost:?}");
    }
}
