//! Reading the `models.dev` JSON document into catalog entries.

use std::fmt::{self, Formatter};

use serde::Deserializer;
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, Visitor};
use serde_json::Value;

use crate::catalog::ModelEntry;
use crate::effort::Thinks;
use crate::local::local_address;
use crate::providers::{ProviderEntry, format_for_npm, key_variable, trusted_address};

/// The models and providers read from a `models.dev` document.
pub(super) struct ParsedCatalog {
    pub(super) models: Vec<ModelEntry>,
    pub(super) providers: Vec<ProviderEntry>,
}

/// Parses the `models.dev` provider-keyed JSON document into [`ModelEntry`] records.
///
/// The document is large and most of it is not needed, so each model is read, kept or dropped before the next one.
pub fn parse_models_dev_json(raw: &str) -> Result<Vec<ModelEntry>, String> {
    parse_list(raw).map(|list| list.models)
}

pub(super) fn parse_list(raw: &str) -> Result<ParsedCatalog, String> {
    let mut out = ParsedCatalog {
        models: Vec::new(),
        providers: Vec::new(),
    };
    let mut reader = serde_json::Deserializer::from_str(raw);
    let read = Providers(&mut out).deserialize(&mut reader);
    read.map_err(|e| format!("invalid models.dev JSON: {e}"))?;
    reader.end().map_err(|e| format!("invalid models.dev JSON: {e}"))?;
    Ok(out)
}

/// The whole document: providers by name.
struct Providers<'a>(&'a mut ParsedCatalog);

/// One provider, of which `models`, `api`, `npm`, `name`, `env` and `doc` are read.
struct Provider<'a> {
    out: &'a mut ParsedCatalog,
    id: String,
}

/// The models of one provider, by name.
struct Models<'a>(&'a mut Vec<ModelEntry>, String);

impl<'de> DeserializeSeed<'de> for Providers<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<(), D::Error> {
        reader.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Providers<'_> {
    type Value = ();
    fn expecting(&self, out: &mut Formatter) -> fmt::Result {
        out.write_str("an object of providers")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(name) = map.next_key::<String>()? {
            // What a server of the user has installed, only that server knows.
            if local_address(&name).is_some() {
                map.next_value::<IgnoredAny>()?;
            } else {
                map.next_value_seed(Provider { out: self.0, id: name })?;
            }
        }
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for Provider<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<(), D::Error> {
        reader.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Provider<'_> {
    type Value = ();
    fn expecting(&self, out: &mut Formatter) -> fmt::Result {
        out.write_str("a provider")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut api = None;
        let mut npm = None;
        let mut name = None;
        let mut env = Value::Null;
        let mut docs = Value::Null;
        while let Some(field) = map.next_key::<String>()? {
            match field.as_str() {
                "models" => map.next_value_seed(Models(&mut self.out.models, self.id.clone()))?,
                "api" => api = map.next_value::<Option<String>>()?,
                "npm" => npm = map.next_value::<Option<String>>()?,
                "name" => name = map.next_value::<Option<String>>()?,
                // Nice to have, so in a shape of its own it only goes missing.
                "env" => env = map.next_value()?,
                "doc" => docs = map.next_value()?,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        let id = provider_id(&self.id).to_owned();
        let name = name.unwrap_or_else(|| id.clone());
        let key_env = env
            .as_array()
            .and_then(|names| {
                names
                    .iter()
                    .filter_map(Value::as_str)
                    .find(|name| key_variable(&id, name))
            })
            .map(str::to_owned);
        self.out.providers.push(ProviderEntry {
            id,
            name,
            address: api.as_deref().and_then(trusted_address),
            format: format_for_npm(npm.as_deref().unwrap_or("")),
            key_env,
            docs: docs.as_str().and_then(trusted_address),
        });
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for Models<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<(), D::Error> {
        reader.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Models<'_> {
    type Value = ();
    fn expecting(&self, out: &mut Formatter) -> fmt::Result {
        out.write_str("an object of models")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some((id, meta)) = map.next_entry::<String, Value>()? {
            if let Some(model) = entry(&self.1, id, &meta) {
                self.0.push(model);
            }
        }
        Ok(())
    }
}

fn provider_id(name: &str) -> &str {
    // The list has its own name for the provider that ez calls `bedrock`.
    if name == "amazon-bedrock" { "bedrock" } else { name }
}

fn entry(provider: &str, id: String, meta: &Value) -> Option<ModelEntry> {
    let provider = provider_id(provider);
    if meta.get("status").and_then(Value::as_str) == Some("deprecated") {
        return None;
    }
    let price = |name: &str| meta.get("cost").and_then(|cost| cost.get(name)).and_then(Value::as_f64);
    let input = price("input");
    let output = price("output");
    // OpenCode's free models only work in OpenCode clients; other clients get a refusal.
    let free_tier = matches!(provider, "opencode" | "opencode-go")
        && (id.to_ascii_lowercase().contains("free") || (input == Some(0.0) && output == Some(0.0)));
    if free_tier {
        return None;
    }
    let limit = |name: &str| {
        meta.get("limit")
            .and_then(|limit| limit.get(name))
            .and_then(Value::as_u64)
            .filter(|value| *value > 0)
    };
    let over = meta.get("provider");
    Some(ModelEntry {
        provider: provider.to_owned(),
        label: meta.get("name").and_then(Value::as_str).unwrap_or(&id).to_owned(),
        id,
        address: over
            .and_then(|provider| provider.get("api"))
            .and_then(Value::as_str)
            .and_then(trusted_address),
        format: over
            .and_then(|provider| provider.get("npm"))
            .and_then(Value::as_str)
            .map(format_for_npm),
        context_window: limit("context").unwrap_or(128_000),
        input_per_million: input,
        output_per_million: output,
        cache_read_per_million: price("cache_read"),
        cache_write_per_million: price("cache_write"),
        local: false,
        supports_tools: meta.get("tool_call").and_then(Value::as_bool).unwrap_or(true),
        max_input: limit("input"),
        reads_images: meta
            .pointer("/modalities/input")
            .and_then(Value::as_array)
            .map(|kinds| kinds.iter().any(|kind| kind == "image")),
        max_output: limit("output"),
        thinks: Thinks::from_options(meta.get("reasoning_options")),
        released: meta.get("release_date").and_then(Value::as_str).map(str::to_owned),
    })
}
