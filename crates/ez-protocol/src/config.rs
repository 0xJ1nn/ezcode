//! Everything a user can set, as the config file has it.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::effort::Effort;
use crate::hooks::Hooks;
use crate::lsp::Lsp;
use crate::mcp::{Guests, McpServer};
use crate::model_routes::ModelRoutes;
use crate::provider_config::ProviderConfig;
use crate::settings::{Look, Motion, PermissionMode, Setting, TranscriptMode, WhileWorking};
use crate::styles::StyleChoices;
use crate::web_search::WebSearch;

/// Permission rule lists configured by the user or project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PermissionRules {
    /// Active mode controlling default prompt behaviour.
    pub mode: PermissionMode,
    /// Whether Build and Auto run commands in the sandbox. Without it, Build asks before each one.
    pub sandbox: bool,
    /// Wildcard command or path patterns allowed without asking.
    pub allow: Vec<String>,
    /// Wildcard command or path patterns always refused.
    pub deny: Vec<String>,
}

impl Default for PermissionRules {
    fn default() -> Self {
        Self {
            mode: PermissionMode::default(),
            sandbox: true,
            allow: Vec::new(),
            deny: Vec::new(),
        }
    }
}

/// Full ezCODE configuration loaded from user and project JSONC files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Active terminal colour look.
    pub look: Look,
    /// Active animation intensity.
    pub motion: Motion,
    /// Enable mouse clicks, wheel scroll, and drag selection.
    pub mouse: bool,
    /// Show timestamps and durations on transcript steps.
    pub timestamps: bool,
    /// How tool calls and details appear in the active chat transcript.
    pub transcript: TranscriptMode,
    /// Active provider name (e.g. `anthropic`, `openai`, `ollama`). Empty until one is picked.
    pub provider: String,
    /// Active model identifier inside `provider`.
    pub model: String,
    /// How hard the model thinks. One that does not know the level gets the nearest one it does.
    pub effort: Effort,
    /// Optional base URL override for OpenAI-compatible or local servers.
    pub base_url: Option<String>,
    /// How many tokens `model` can hold, for a model the catalog does not know.
    pub context_window: Option<u64>,
    /// Other models that sum up, check steps, or go on when `model` does not answer.
    pub models: ModelRoutes,
    /// Per-provider addresses, formats, key variables and model limits.
    pub providers: BTreeMap<String, ProviderConfig>,
    /// Active permission mode and allow/deny rule patterns.
    pub permissions: PermissionRules,
    /// What Enter does with a message while a turn runs.
    pub while_working: WhileWorking,
    /// Whether the first-run onboarding/intro screen has been completed.
    pub onboarded: bool,
    /// Element styles for tabs, the bottom bar, tokens, tools and thinking.
    pub styles: StyleChoices,
    /// Configured MCP servers, keyed by server name.
    pub mcp: BTreeMap<String, McpServer>,
    /// Limits applied to guest MCP servers.
    pub guests: Guests,
    /// Your own commands that run at fixed moments of a session.
    pub hooks: Hooks,
    /// Language servers that say what is wrong with the code after the model changed it.
    pub lsp: Lsp,
    /// Who answers web searches: `exa`, `parallel`, or your own SearXNG server by its address.
    pub web_search: WebSearch,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            look: Look::Void,
            motion: Motion::Full,
            mouse: true,
            timestamps: true,
            transcript: TranscriptMode::default(),
            // Paying for a model or running one locally is the user's choice, so none is made here.
            provider: String::new(),
            model: String::new(),
            effort: Effort::Medium,
            base_url: None,
            context_window: None,
            models: ModelRoutes::default(),
            providers: BTreeMap::new(),
            permissions: PermissionRules::default(),
            while_working: WhileWorking::Queue,
            onboarded: false,
            styles: StyleChoices::default(),
            mcp: BTreeMap::new(),
            guests: Guests::default(),
            hooks: Hooks::default(),
            lsp: Lsp::default(),
            web_search: WebSearch::default(),
        }
    }
}

impl Config {
    /// Generates the JSON Schema for editor completion of `config.jsonc`.
    pub fn json_schema() -> serde_json::Value {
        let mut schema = schemars::schema_for!(Config).to_value();
        if let Some(properties) = schema.get_mut("properties").and_then(serde_json::Value::as_object_mut) {
            properties.insert(
                "$schema".to_owned(),
                serde_json::json!({ "type": "string", "format": "uri" }),
            );
        }
        schema
    }

    /// Puts the value of a setting in.
    pub fn apply(&mut self, setting: Setting) {
        match setting {
            Setting::Look(look) => self.look = look,
            Setting::Motion(motion) => self.motion = motion,
            Setting::Mouse(on) => self.mouse = on,
            Setting::Timestamps(on) => self.timestamps = on,
            Setting::Transcript(mode) => self.transcript = mode,
            Setting::Mode(mode) => self.permissions.mode = mode,
            Setting::Sandbox(on) => self.permissions.sandbox = on,
            Setting::Model(model) => {
                if self.provider != model.provider {
                    self.base_url = None;
                    self.context_window = None;
                }
                self.provider = model.provider;
                self.model = model.id;
            }
            Setting::Effort(effort) => self.effort = effort,
            Setting::Styles(styles) => self.styles = styles,
            Setting::WhileWorking(choice) => self.while_working = choice,
            Setting::Onboarded(done) => self.onboarded = done,
            Setting::ProviderBaseUrl { provider, base_url } => {
                self.providers.entry(provider).or_default().base_url = Some(base_url);
            }
            Setting::Hooks(hooks) => self.hooks = hooks,
            Setting::McpServer { name, server } => match server {
                Some(server) => drop(self.mcp.insert(name, server)),
                None => drop(self.mcp.remove(&name)),
            },
        }
    }
}
