//! The hooks of a folder for a window: which there are, and the user's answer to those a project brings.

use std::path::{Path, PathBuf};

use ez_ext::TrustStatus;
use ez_protocol::{Hooks, HooksAnswer, HooksAsk, HooksHere, ProjectHooks, UiUpdate};

use crate::hooks::{allow_hooks, forget_hooks, hooks_of_project};
use crate::host::{Host, WindowId};

impl Host {
    /// Does what a window wants with the hooks of a folder, then tells it how they are.
    pub(super) fn hooks(&self, window: WindowId, folder: PathBuf, ask: HooksAsk) {
        let Some(open) = self.windows.get(&window) else {
            return;
        };
        let (updates, own) = (open.updates.clone(), open.start.cfg.hooks.clone());
        tokio::task::spawn_blocking(move || {
            let here = hooks_here(&folder, own, ask);
            let _ = updates.send(UiUpdate::Hooks(folder, Box::new(here)));
        });
    }
}

fn hooks_here(folder: &Path, own: Hooks, ask: HooksAsk) -> HooksHere {
    let settled = match ask {
        HooksAsk::List => Ok(()),
        HooksAsk::Allow(shown) => allow(folder, &shown),
        HooksAsk::Forget => forget(folder),
    };
    let (project, unread) = match hooks_of_project(folder) {
        Ok(found) => (found, None),
        Err(why) => (None, Some(why)),
    };
    HooksHere {
        own,
        project: project.map(|project| ProjectHooks {
            hooks: project.set.hooks,
            answer: match project.status {
                TrustStatus::Agreed => HooksAnswer::Yes,
                TrustStatus::New => HooksAnswer::None,
                TrustStatus::Changed { .. } => HooksAnswer::ToOthers,
            },
        }),
        problem: settled.err().or(unread),
    }
}

/// Keeps the user's yes, unless the project has other hooks by now than they were shown.
fn allow(folder: &Path, shown: &Hooks) -> Result<(), String> {
    match hooks_of_project(folder)? {
        Some(project) if project.set.hooks == *shown => allow_hooks(&project.set),
        _ => Err("the project has changed its hooks since you looked".to_owned()),
    }
}

fn forget(folder: &Path) -> Result<(), String> {
    let place = hooks_of_project(folder)
        .ok()
        .flatten()
        .map(|project| project.set.folder);
    forget_hooks(place.as_deref().unwrap_or(folder)).map(drop)
}
