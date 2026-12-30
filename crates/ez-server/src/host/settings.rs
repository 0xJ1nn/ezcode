//! The settings a window works with: read, saved, and told to a window that has no engine.

use std::path::Path;

use ez_protocol::{Config, SessionAction, Setting, Start, UiUpdate};

use crate::host::mcp_desk::DeskNote;
use crate::host::{Host, Updates, WindowId};

impl Host {
    /// Writes settings, against what the files say and not against what a flag or a switch made
    /// of it for this run.
    pub(super) fn save(&mut self, window: WindowId, settings: Vec<Setting>) {
        let Some(from) = self.windows.get_mut(&window) else {
            return;
        };
        let addresses: Vec<(String, String)> = settings.iter().filter_map(new_address).collect();
        let new_servers = settings
            .iter()
            .any(|setting| matches!(setting, Setting::McpServer { .. }));
        let new_hooks = settings.iter().any(|setting| matches!(setting, Setting::Hooks(_)));
        let mut next = from.start.saved.clone();
        for setting in settings {
            // These are about how to work from now on, so the window's open sessions follow.
            let follow = if let Setting::Effort(effort) = &setting {
                Some(SessionAction::SetEffort(*effort))
            } else if let Setting::Sandbox(on) = &setting {
                Some(SessionAction::SetSandbox(*on))
            } else {
                None
            };
            if let Some(action) = follow {
                for slot in self.sessions.values_mut().filter(|slot| slot.live.is_shown_in(window)) {
                    slot.tell(window, action.clone());
                }
            }
            next.apply(setting);
        }
        let Some(path) = ez_core::user_config_path() else {
            return;
        };
        match ez_core::save_config(&from.start.saved, &next, &path) {
            Ok(()) => {
                for (provider, base_url) in addresses {
                    from.start.cfg.apply(Setting::ProviderBaseUrl { provider, base_url });
                }
                from.start.saved = next;
                if new_servers {
                    let own = &from.start.cfg.mcp;
                    for desk in from.desks.values() {
                        let _ = desk.send(DeskNote::Own(own.clone()));
                    }
                    for slot in self.sessions.values().filter(|slot| slot.live.is_shown_in(window)) {
                        slot.mcp.change(own.clone());
                    }
                }
                if new_hooks {
                    for slot in self.sessions.values().filter(|slot| slot.live.is_shown_in(window)) {
                        slot.hooks.change(from.start.cfg.hooks.clone());
                    }
                }
                if from.start.reads_files {
                    let _ = from.updates.send(UiUpdate::Settings(Box::new(from.start.cfg.clone())));
                }
            }
            Err(error) => self.toast(window, "cannot save config", Some(error.to_string()), true),
        }
    }
}

/// Reads the config files for a window that has no engine to do it, and tells it what they say.
pub(super) fn read_files(start: &mut Start, updates: &Updates) {
    match ez_core::load_config(ez_core::user_config_path().as_deref(), &start.cwd) {
        Ok(loaded) => {
            start.cfg = loaded.config.clone();
            start.saved = loaded.config;
        }
        Err(error) => {
            let _ = updates.send(UiUpdate::Toast {
                text: "cannot read the settings".to_owned(),
                sub: Some(error.to_string()),
                error: true,
            });
        }
    }
    let _ = updates.send(UiUpdate::Settings(Box::new(start.cfg.clone())));
}

/// Another project's own rules apply to a session that works there.
pub(super) fn config_for(start: &Start, folder: &Path) -> Config {
    let mut cfg = start.cfg.clone();
    if folder != start.cwd
        && let Ok(theirs) = ez_core::load_config(ez_core::user_config_path().as_deref(), folder)
    {
        cfg.permissions = theirs.config.permissions;
    }
    cfg
}

/// The provider and the address a setting gives it.
pub(super) fn new_address(setting: &Setting) -> Option<(String, String)> {
    let Setting::ProviderBaseUrl { provider, base_url } = setting else {
        return None;
    };
    Some((provider.clone(), base_url.clone()))
}
