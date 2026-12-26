//! The `providers` part of the configuration.

use std::collections::BTreeMap;
use std::path::Path;

use ez_models::providers::ApiFormat;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::ConfigError;
use crate::env_key::valid_variable;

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

/// Refuses key literals in the config before they can be mistaken for a key variable.
pub(crate) fn refuse_key_literals<'v>(value: &'v serde_json::Value, path: &Path) -> Result<(), ConfigError> {
    let refused = |field: &str| ConfigError::Parse {
        path: path.display().to_string(),
        message: format!(
            "`{field}` holds a key in the file; add a key with /login, or name an environment variable with key_env"
        ),
    };
    // What is no table of settings can be a key put in the wrong place, and a parse error would repeat it.
    let table = |name: &str, value: &'v serde_json::Value| match value {
        serde_json::Value::Object(object) => Ok(object),
        _ => Err(ConfigError::Parse {
            path: path.display().to_string(),
            message: format!("`{name}` must be a table; add a key with /login, or name its variable with key_env"),
        }),
    };
    let find = |object: &serde_json::Map<String, serde_json::Value>| {
        ["api_key", "apiKey", "key"]
            .into_iter()
            .find(|field| object.contains_key(*field))
    };
    if let Some(field) = value.as_object().and_then(find) {
        return Err(refused(field));
    }
    let Some(providers) = value.get("providers") else {
        return Ok(());
    };
    let providers = table("providers", providers)?;
    for (name, provider) in providers {
        let provider = table(name, provider)?;
        if let Some(field) = find(provider) {
            return Err(refused(field));
        }
        let Some(models) = provider.get("models") else {
            continue;
        };
        let models = table("models", models)?;
        for (id, model) in models {
            let model = table(id, model)?;
            if let Some(field) = find(model) {
                return Err(refused(field));
            }
        }
    }
    Ok(())
}

/// Refuses a provider key variable name that cannot be an environment variable.
pub(crate) fn refuse_bad_key_env(value: &serde_json::Value, path: &Path) -> Result<(), ConfigError> {
    let Some(providers) = value.get("providers").and_then(serde_json::Value::as_object) else {
        return Ok(());
    };
    for (name, provider) in providers {
        let Some(entry) = provider.as_object() else {
            continue;
        };
        let Some(value) = entry.get("key_env") else {
            continue;
        };
        let valid = match value {
            serde_json::Value::String(name) => valid_variable(name),
            serde_json::Value::Null => true,
            _ => false,
        };
        if !valid {
            return Err(ConfigError::Parse {
                path: path.display().to_string(),
                message: format!(
                    "`providers.{name}.key_env` needs the name of an environment variable, such as ACME_API_KEY"
                ),
            });
        }
    }
    Ok(())
}
