//! What every session and window shares about providers: where they are, and the model list, kept as new as upstream's.

use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use ez_core::config::Config;
use ez_models::{CATALOG_CHECK, Catalog, default_catalog_cache_path};
use ez_protocol::UiUpdate;
use ez_tools::Environment;

use crate::host::{Host, WindowId};
use crate::model_servers::{configured_models, models_here, wanting_keys};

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
        tokio::spawn(async move {
            let cache = default_catalog_cache_path();
            let tell = |catalog: Catalog| {
                for window in &windows {
                    let _ = window.send(UiUpdate::Models(catalog.list.clone()));
                }
            };
            let current = lock(&shared).clone();
            let installed = models_here(&cfg, &current).await;
            let wanting = wanting_keys(&cfg, &installed, &current).await;
            if write(&shared).set_local(installed, cache.as_deref()) {
                tell(lock(&shared).clone());
            }
            if let Some(catalog) = newer_list(&shared, CATALOG_CHECK).await {
                tell(catalog);
            }
            // Last, since their keys can be behind a keychain that waits for its password.
            if !wanting.is_empty() {
                let current = lock(&shared).clone();
                let installed = configured_models(&cfg, &env, &wanting, &current).await;
                if write(&shared).set_local(installed, cache.as_deref()) {
                    tell(lock(&shared).clone());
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
}
