//! One setting changed by the user.

use ez_models::Effort;
use ez_protocol::ModelId;
use serde::{Deserialize, Serialize};

use crate::config::{Config, LayoutMode, Look, Motion, PermissionMode, WhileWorking};
use crate::styles::StyleChoices;

/// A setting and its new value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Setting {
    /// Colour theme.
    Look(Look),
    /// How much moves.
    Motion(Motion),
    /// Layout preference.
    Layout(LayoutMode),
    /// Mouse reporting.
    Mouse(bool),
    /// Timestamps on transcript steps.
    Timestamps(bool),
    /// The permission mode sessions start in.
    Mode(PermissionMode),
    /// Whether commands run in the sandbox.
    Sandbox(bool),
    /// The model sessions start with.
    Model(ModelId),
    /// How hard the model thinks.
    Effort(Effort),
    /// How each element is drawn.
    Styles(StyleChoices),
    /// Whether the left panel shows.
    LeftPanel(bool),
    /// Whether the right panel shows.
    RightPanel(bool),
    /// What Enter does with a message while a turn runs.
    WhileWorking(WhileWorking),
    /// Whether setup has been finished.
    Onboarded(bool),
    /// The address of one provider, saved under `providers.<name>.base_url`.
    ProviderBaseUrl {
        /// Provider identifier.
        provider: String,
        /// Address of the provider's endpoint.
        base_url: String,
    },
}

impl Setting {
    /// Puts the value in a config.
    pub fn apply(self, config: &mut Config) {
        match self {
            Self::Look(look) => config.look = look,
            Self::Motion(motion) => config.motion = motion,
            Self::Layout(layout) => config.layout = layout,
            Self::Mouse(on) => config.mouse = on,
            Self::Timestamps(on) => config.timestamps = on,
            Self::Mode(mode) => config.permissions.mode = mode,
            Self::Sandbox(on) => config.permissions.sandbox = on,
            Self::Model(model) => {
                if config.provider != model.provider {
                    config.base_url = None;
                    config.context_window = None;
                }
                config.provider = model.provider;
                config.model = model.id;
            }
            Self::Effort(effort) => config.effort = effort,
            Self::Styles(styles) => config.styles = styles,
            Self::LeftPanel(on) => config.left_panel = Some(on),
            Self::RightPanel(on) => config.right_panel = Some(on),
            Self::WhileWorking(choice) => config.while_working = choice,
            Self::Onboarded(done) => config.onboarded = done,
            Self::ProviderBaseUrl { provider, base_url } => {
                config.providers.entry(provider).or_default().base_url = Some(base_url);
            }
        }
    }
}
