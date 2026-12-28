//! The `providers` part of the configuration.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api_format::ApiFormat;

/// Limits for one model of a configured provider.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ProviderModelConfig {
    /// Tokens the model can hold, when the catalog does not know.
    pub context_window: Option<u64>,
    /// Most tokens the model may write in one reply.
    pub max_output: Option<u64>,
}

/// One provider in the user's config: where it answers, how it speaks and how to find its key.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ProviderConfig {
    /// Address of the provider's endpoint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// Wire format the provider speaks; the catalog's when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<ApiFormat>,
    /// Environment variable that holds this provider's key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_env: Option<String>,
    /// Limits by model id.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<String, ProviderModelConfig>,
}
