//! Counts tokens the same way for every tool, whichever API format it speaks.

use std::ops::AddAssign;
use std::str::FromStr;

use anyhow::{Context, Error, Result};
use serde_json::Value;

/// The tokens of one or more requests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Usage {
    pub(crate) requests: u64,
    /// Everything that was sent, the part from the cache included.
    pub(crate) input: u64,
    pub(crate) cached: u64,
    pub(crate) output: u64,
}

impl AddAssign for Usage {
    fn add_assign(&mut self, other: Self) {
        self.requests += other.requests;
        self.input += other.input;
        self.cached += other.cached;
        self.output += other.output;
    }
}

/// Dollars for a million tokens.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Price {
    input: f64,
    cached: f64,
    output: f64,
}

impl FromStr for Price {
    type Err = Error;
    fn from_str(text: &str) -> Result<Self> {
        let numbers: Vec<f64> = text.split(',').map(str::parse).collect::<Result<_, _>>()?;
        let [input, cached, output] = numbers[..] else {
            return Err(Error::msg("--price needs three numbers, as in 0.15,0.003,0.60"));
        };
        Ok(Self { input, cached, output })
    }
}

impl Price {
    pub(crate) fn of(self, usage: Usage) -> f64 {
        let fresh = usage.input.saturating_sub(usage.cached) as f64;
        (fresh * self.input + usage.cached as f64 * self.cached + usage.output as f64 * self.output) / 1e6
    }
}

/// Reads the usage from a whole reply: one JSON value, or a stream of events.
pub(crate) fn read(reply: &str) -> Result<Usage> {
    let mut usage = Usage {
        requests: 1,
        ..Usage::default()
    };
    let mut told = false;
    let events = reply.lines().filter_map(|line| line.strip_prefix("data:"));
    let values = std::iter::once(reply).chain(events);
    for value in values.filter_map(|text| serde_json::from_str::<Value>(text.trim()).ok()) {
        // Anthropic puts it in `message` at first, OpenAI's Responses in `response` at the end.
        for place in ["/usage", "/message/usage", "/response/usage"] {
            if let Some(found) = value.pointer(place).filter(|found| found.is_object()) {
                told = true;
                take(&mut usage, found);
            }
        }
    }
    told.then_some(usage).context("the reply does not tell its usage")
}

/// Counts in a stream only grow, so the largest is the last.
fn take(usage: &mut Usage, found: &Value) {
    let number = |place: &str| found.pointer(place).and_then(Value::as_u64);
    let first = |places: &[&str]| places.iter().find_map(|place| number(place)).unwrap_or(0);
    let cached = first(&[
        "/prompt_tokens_details/cached_tokens",
        "/input_tokens_details/cached_tokens",
        "/cache_read_input_tokens",
    ]);
    // Anthropic counts what the cache read and wrote apart from the input.
    let apart = first(&["/cache_read_input_tokens"]) + first(&["/cache_creation_input_tokens"]);
    usage.input = usage.input.max(first(&["/prompt_tokens", "/input_tokens"]) + apart);
    usage.cached = usage.cached.max(cached);
    usage.output = usage.output.max(first(&["/completion_tokens", "/output_tokens"]));
}

#[cfg(test)]
mod tests {
    use super::{Price, Usage, read};

    fn counted(reply: &str) -> Option<(u64, u64, u64)> {
        read(reply).ok().map(|usage| (usage.input, usage.cached, usage.output))
    }

    #[test]
    fn every_format_is_counted_the_same_way() {
        let chat = "data: {\"choices\":[],\"usage\":null}\n\n\
            data: {\"usage\":{\"prompt_tokens\":100,\"prompt_tokens_details\":{\"cached_tokens\":60},\"completion_tokens\":7}}\n\n\
            data: [DONE]\n";
        let messages = "event: message_start\n\
            data: {\"message\":{\"usage\":{\"input_tokens\":30,\"cache_read_input_tokens\":60,\"cache_creation_input_tokens\":10,\"output_tokens\":1}}}\n\n\
            data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":7}}\n";
        let responses = "data: {\"response\":{\"usage\":{\"input_tokens\":100,\"input_tokens_details\":{\"cached_tokens\":60},\"output_tokens\":7}}}\n";
        let whole = "{\n\"usage\": {\"prompt_tokens\": 100, \"prompt_tokens_details\": {\"cached_tokens\": 60}, \"completion_tokens\": 7}\n}";
        for reply in [chat, messages, responses, whole] {
            assert_eq!(counted(reply), Some((100, 60, 7)), "{reply}");
        }
        assert_eq!(counted("data: [DONE]"), None);
    }

    #[test]
    fn tokens_from_the_cache_have_their_own_price() {
        let price: Option<Price> = "1,0.1,2".parse().ok();
        let usage = Usage {
            requests: 1,
            input: 1_000_000,
            cached: 500_000,
            output: 1_000_000,
        };
        assert_eq!(price.map(|price| price.of(usage)), Some(2.55));
        assert!("1,2".parse::<Price>().is_err());
    }
}
