//! The hooks of a session: the user's own, and those of the project once the user has agreed to them.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::{HookRunner, load_project_hooks};
use ez_ext::{HookCommands, HookSet, HookTrust, TrustStatus};
use ez_protocol::{Config, Environment, Guests, Hooks};

/// The hooks one folder has.
#[derive(Debug)]
pub struct SessionHooks {
    own: Mutex<Hooks>,
    guests: Guests,
    folder: PathBuf,
    env: Environment,
    /// What the user was last told about the project's.
    told: Mutex<Option<String>>,
}

/// The hooks a project brings, and whether they may run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HooksOfProject {
    /// What they are.
    pub set: HookSet,
    /// Whether the user has agreed to them.
    pub status: TrustStatus,
}

impl SessionHooks {
    /// The hooks `cfg` has, and those of the project `folder` is in.
    pub fn new(cfg: &Config, folder: &Path, env: Environment) -> Self {
        Self {
            own: Mutex::new(cfg.hooks.clone()),
            guests: cfg.guests,
            folder: folder.to_path_buf(),
            env,
            told: Mutex::default(),
        }
    }

    /// Goes on with these hooks of the user's own, from the next turn on.
    pub fn change(&self, own: Hooks) {
        *self.own.lock().unwrap_or_else(PoisonError::into_inner) = own;
    }

    /// What runs in the next turn. The project's are looked at each time, since the user may have agreed to them or
    /// the project may have changed them. `tell` reaches the user, now and while hooks run.
    pub async fn ready(&self, tell: impl Fn(String) + Send + Sync + 'static) -> Option<Arc<dyn HookRunner>> {
        let folder = self.folder.clone();
        let project = tokio::task::spawn_blocking(move || hooks_of_project(&folder)).await;
        let mut sets = Vec::new();
        let own = self.own.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if !own.is_empty() {
            sets.push(HookSet {
                hooks: own,
                folder: self.folder.clone(),
            });
        }
        let news = match project.unwrap_or_else(|_| Err("could not be read".to_owned())) {
            Ok(None) => None,
            Ok(Some(HooksOfProject { set, status })) => match status {
                TrustStatus::Agreed => {
                    sets.push(set);
                    None
                }
                waits => Some(format!("the hooks of this project: {}", in_words(&waits))),
            },
            Err(why) => Some(format!("the hooks of this project: {why}")),
        };
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(news) = &news
            && told.as_ref() != Some(news)
        {
            tell(news.clone());
        }
        *told = news;
        if sets.is_empty() {
            return None;
        }
        Some(Arc::new(HookCommands {
            sets,
            guests: self.guests,
            env: self.env.clone(),
            overflow: std::env::temp_dir(),
            tell: Box::new(tell),
            rounds: AtomicU32::new(0),
        }))
    }
}

/// The hooks the project of `folder` brings.
pub fn hooks_of_project(folder: &Path) -> Result<Option<HooksOfProject>, String> {
    let Some(found) = load_project_hooks(folder).map_err(|error| error.to_string())? else {
        return Ok(None);
    };
    let set = HookSet {
        hooks: found.hooks,
        folder: found.folder,
    };
    let status = trust()?.check(&set).map_err(|error| error.to_string())?;
    Ok(Some(HooksOfProject { set, status }))
}

/// Keeps the user's yes to these hooks as they are.
pub fn allow_hooks(set: &HookSet) -> Result<(), String> {
    trust()?.agree(set).map_err(|error| error.to_string())
}

/// Takes the user's yes to the hooks of the project in `folder` back. False when there was none.
pub fn forget_hooks(folder: &Path) -> Result<bool, String> {
    trust()?.forget(folder).map_err(|error| error.to_string())
}

fn trust() -> Result<HookTrust, String> {
    let state = ez_protocol::home::state_dir().ok_or("there is no home folder to keep your answers in")?;
    Ok(HookTrust::new(state.join("ezcode").join("hooks").join("allowed.json")))
}

/// Whether hooks run, and what to do when they do not.
pub fn in_words(status: &TrustStatus) -> &'static str {
    match status {
        TrustStatus::Agreed => "allowed",
        TrustStatus::New => "wait for your yes: ez hooks allow",
        TrustStatus::Changed { .. } => "are not what you said yes to any more. To look at them again: ez hooks allow",
    }
}
