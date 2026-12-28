//! One setting changed by the user.

use ez_protocol::Setting;

use crate::config::Config;

impl Config {
    /// Puts the value of a setting in.
    pub fn apply(&mut self, setting: Setting) {
        match setting {
            Setting::Look(look) => self.look = look,
            Setting::Motion(motion) => self.motion = motion,
            Setting::Mouse(on) => self.mouse = on,
            Setting::Timestamps(on) => self.timestamps = on,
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
        }
    }
}
