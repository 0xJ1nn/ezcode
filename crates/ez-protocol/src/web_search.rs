//! Who answers web searches.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The service that answers web searches. When it fails, no other is asked.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WebSearch {
    /// Exa, without an account up to its free limit.
    #[default]
    Exa,
    /// Parallel, without an account up to its free limit.
    Parallel,
    /// Your own SearXNG server, by its address.
    Searxng(String),
}

#[cfg(test)]
mod tests {
    use super::WebSearch;

    #[test]
    fn a_service_is_a_name_or_an_address() -> Result<(), serde_json::Error> {
        let read = serde_json::from_str::<WebSearch>;
        assert_eq!(read(r#""parallel""#)?, WebSearch::Parallel);
        let own = WebSearch::Searxng("http://localhost:8888".to_owned());
        assert_eq!(read(r#"{ "searxng": "http://localhost:8888" }"#)?, own);
        assert!(read(r#""searxng""#).is_err());
        assert!(read(r#""other""#).is_err());
        Ok(())
    }
}
