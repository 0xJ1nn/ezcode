//! Which other models do a part of a session's work.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::event::ModelId;

/// Models beside the one of the session. None is named until the user names it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ModelRoutes {
    /// Sums up a long conversation. Without it, the model of the session does.
    pub summary: Option<ModelName>,
    /// Checks a risky step in Auto. Without it, the model of the session does.
    pub check: Option<ModelName>,
    /// Go on with a turn when the model of the session does not answer, in this order.
    pub fallback: Vec<ModelName>,
}

/// A model as the user writes it: `provider/model`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub struct ModelName(pub ModelId);

impl TryFrom<String> for ModelName {
    type Error = String;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        match name.split_once('/') {
            Some((provider, id)) if !provider.trim().is_empty() && !id.trim().is_empty() => Ok(Self(ModelId {
                provider: provider.trim().to_owned(),
                id: id.trim().to_owned(),
            })),
            _ => Err(format!("`{name}` is not a model; write it as provider/model")),
        }
    }
}

impl From<ModelName> for String {
    fn from(ModelName(model): ModelName) -> Self {
        model.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::{ModelName, ModelRoutes};
    use crate::event::ModelId;

    #[test]
    fn a_model_is_a_provider_and_its_own_name() -> Result<(), serde_json::Error> {
        let json = r#"{"summary":"groq/small","check":null,"fallback":["openrouter/vendor/large"]}"#;
        let routes: ModelRoutes = serde_json::from_str(json)?;
        let model = |provider: &str, id: &str| {
            ModelName(ModelId {
                provider: provider.to_owned(),
                id: id.to_owned(),
            })
        };
        assert_eq!(routes.summary, Some(model("groq", "small")));
        assert_eq!(routes.check, None);
        assert_eq!(routes.fallback, [model("openrouter", "vendor/large")]);
        assert_eq!(serde_json::to_string(&routes)?, json);
        Ok(())
    }

    #[test]
    fn a_name_without_a_provider_is_refused_by_name() {
        for name in ["large", "/large", "openai/", " / "] {
            let read = serde_json::from_value::<ModelName>(name.into());
            assert!(read.is_err_and(|why| why.to_string().contains(name)), "{name}");
        }
    }
}
