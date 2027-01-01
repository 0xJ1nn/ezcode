//! What every session and window shares about providers: where they are, and the model list, kept as new as upstream's.

use std::collections::BTreeSet;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use ez_core::secrets::KeychainStore;
use ez_models::{CATALOG_CHECK, Catalog, default_catalog_cache_path, local_address};
use ez_protocol::{AuthMode, Config, Environment, UiUpdate};

use crate::host::{Host, Updates, WindowId};
use crate::model_servers::{configured_models, configured_providers, models_here, wanting_keys};
use crate::provider_key::key_variable_with;
use crate::saved_keys::saved_keys;

/// The catalog every session reads its model's limits from.
pub(super) type SharedCatalog = Arc<RwLock<Catalog>>;

/// The catalog after asking upstream for its newest list, when that or the time it was asked differs from what is
/// known here. A copy younger than `keep` is new enough.
async fn newer_list(shared: &SharedCatalog, keep: Duration) -> Option<Catalog> {
    let mut catalog = lock(shared).clone();
    let known = catalog.list.checked_at;
    let changed = catalog.refresh(default_catalog_cache_path().as_deref(), keep).await;
    if !changed.is_ok_and(|changed| changed || catalog.list.checked_at != known) {
        return None;
    }
    // Another window may have listed the local models again in the meantime.
    let local = lock(shared).local_models().cloned().collect();
    catalog.set_local(local, None);
    *write(shared) = catalog.clone();
    Some(catalog)
}

/// Reads the catalog, also after a panic elsewhere: it is only ever replaced whole.
pub(super) fn lock(catalog: &SharedCatalog) -> RwLockReadGuard<'_, Catalog> {
    catalog.read().unwrap_or_else(PoisonError::into_inner)
}

fn write(catalog: &SharedCatalog) -> RwLockWriteGuard<'_, Catalog> {
    catalog.write().unwrap_or_else(PoisonError::into_inner)
}

/// The providers this config and environment can use. The keychain stays closed: who has a key there is written down.
fn usable(cfg: &Config, env: &Environment, catalog: &Catalog) -> Vec<String> {
    let has_key = |name: &&String| {
        let explicit = cfg.providers.contains_key(*name) || cfg.provider == **name;
        if !explicit && (*name == "gemini" || (catalog.list.is_listed && catalog.list.models_of(name).next().is_none()))
        {
            return false;
        }
        let own = cfg
            .providers
            .get(*name)
            .and_then(|settings| settings.key_env.as_deref());
        let listed = catalog.list.provider(name).and_then(|entry| entry.key_env.as_deref());
        let variable = key_variable_with(name, own, listed, env);
        KeychainStore::key_in_env_with(name, variable.as_deref(), |name| env.get(name)).is_some()
    };
    let known: BTreeSet<&String> = catalog.list.providers.keys().chain(cfg.providers.keys()).collect();
    let mut names = saved_keys();
    names.extend(
        cfg.providers
            .iter()
            .filter(|(_, settings)| settings.auth == Some(AuthMode::Oauth))
            .map(|(name, _)| name.clone()),
    );
    names.extend(known.into_iter().filter(has_key).cloned());
    names.extend(
        catalog
            .local_models()
            .filter(|entry| {
                local_address(&entry.provider).is_some()
                    || cfg.providers.contains_key(&entry.provider)
                    || cfg.provider == entry.provider
            })
            .map(|entry| entry.provider.clone()),
    );
    names.extend(Some(cfg.provider.clone()).filter(|name| !name.is_empty()));
    names.into_iter().collect()
}

/// A window that does not look for keys itself, and what its keys are looked for with.
struct Without {
    cfg: Config,
    env: Environment,
    updates: Updates,
}

fn tell_usable(windows: &[Without], catalog: &SharedCatalog) {
    for window in windows {
        let names = usable(&window.cfg, &window.env, &lock(catalog));
        let _ = window.updates.send(UiUpdate::Usable(names));
    }
}

impl Host {
    /// Tells every window and open session where providers are now, as each keeps its own settings.
    pub(super) fn share_addresses(&self, addresses: &[(String, String)]) {
        let windows = self.windows.values().map(|window| &window.configured);
        for configured in windows.chain(self.sessions.values().map(|slot| &slot.configured)) {
            let mut configured = configured.lock().unwrap_or_else(PoisonError::into_inner);
            for (provider, address) in addresses {
                configured.set_address(provider, address);
            }
        }
    }

    /// Asks again for the models of this window's providers, after a provider or its key changed.
    pub(super) fn refresh_catalog_for(&self, window: WindowId) {
        let Some(window) = self.windows.get(&window) else {
            return;
        };
        let (cfg, env) = (window.start.cfg.clone(), window.start.env.clone());
        self.refresh_catalog(cfg, env);
    }

    /// Asks for the local models first: that takes no longer than the servers on this computer do.
    pub(super) fn refresh_catalog(&self, cfg: Config, env: Environment) {
        let (shared, windows) = (Arc::clone(&self.catalog), self.all_updates());
        let without = self.windows.values().filter(|window| window.start.reads_files);
        let without: Vec<Without> = without
            .map(|window| Without {
                cfg: window.start.cfg.clone(),
                env: window.start.env.clone(),
                updates: window.updates.clone(),
            })
            .collect();
        tokio::spawn(async move {
            let cache = default_catalog_cache_path();
            let tell = |catalog: Catalog| {
                for window in &windows {
                    let _ = window.send(UiUpdate::Models(catalog.list.clone()));
                }
            };
            let active = configured_providers(&cfg);
            let pruned = write(&shared).prune_configured(&active, cache.as_deref());
            let current = lock(&shared).clone();
            let installed = models_here(&cfg, &current).await;
            let wanting = wanting_keys(&cfg, &installed, &current).await;
            if write(&shared).set_local(installed, cache.as_deref()) || pruned {
                tell(lock(&shared).clone());
            }
            tell_usable(&without, &shared);
            if let Some(catalog) = newer_list(&shared, CATALOG_CHECK).await {
                tell(catalog);
                tell_usable(&without, &shared);
            }
            // Last, since their keys can be behind a keychain that waits for its password.
            if !wanting.is_empty() {
                let current = lock(&shared).clone();
                let installed = configured_models(&cfg, &env, &wanting, &current).await;
                if write(&shared).set_local(installed, cache.as_deref()) {
                    tell(lock(&shared).clone());
                    tell_usable(&without, &shared);
                }
            }
        });
    }

    /// Asks upstream for changes to the list while windows stay open. No key and no server of the user is involved.
    pub(super) fn check_list(&self) {
        let (shared, windows) = (Arc::clone(&self.catalog), self.all_updates());
        tokio::spawn(async move {
            // The timer decides when. By the age of the copy, a check would find the one before it a moment too new.
            if let Some(catalog) = newer_list(&shared, Duration::ZERO).await {
                for window in windows {
                    let _ = window.send(UiUpdate::Models(catalog.list.clone()));
                }
            }
        });
    }

    /// Force-refreshes the upstream model list immediately on user request and notifies `requester`.
    pub(super) fn force_refresh_catalog(&self, requester: WindowId) {
        let (shared, windows) = (Arc::clone(&self.catalog), self.all_updates());
        let reply = self.windows.get(&requester).map(|w| w.updates.clone());
        tokio::spawn(async move {
            let changed = newer_list(&shared, Duration::ZERO).await;
            if let Some(catalog) = &changed {
                for window in &windows {
                    let _ = window.send(UiUpdate::Models(catalog.list.clone()));
                }
            }
            if let Some(updates) = reply {
                let text = if changed.is_some() {
                    "model list updated"
                } else {
                    "model list is up to date"
                };
                let _ = updates.send(UiUpdate::Toast {
                    text: text.to_owned(),
                    sub: None,
                    error: false,
                });
            }
        });
    }
}
