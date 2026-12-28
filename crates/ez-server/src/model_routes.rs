//! Connects the models the user named beside the one of a session.

use std::sync::{Arc, Mutex, PoisonError, RwLock};

use ez_core::{Connecting, ModelSource};
use ez_models::{AnyProvider, Catalog};
use ez_protocol::{Environment, ModelId};

use crate::provider_key::find_key_with;
use crate::providers::{Configured, connect};

/// Finds the address and the key of any model the user can use.
pub struct AnyModel {
    /// What the user set about providers.
    pub configured: Arc<Mutex<Configured>>,
    /// The known models.
    pub catalog: Arc<RwLock<Catalog>>,
    /// Where keys can stand.
    pub env: Environment,
}

impl AnyModel {
    async fn reach(&self, model: &ModelId) -> Result<Arc<dyn AnyProvider>, String> {
        let configured = self.configured.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let listed = {
            let catalog = self.catalog.read().unwrap_or_else(PoisonError::into_inner);
            let entry = catalog.list.provider(&model.provider);
            entry.and_then(|entry| entry.key_env.clone())
        };
        let key = find_key_with(&model.provider, &configured, listed.as_deref(), &self.env).await;
        let catalog = self.catalog.read().unwrap_or_else(PoisonError::into_inner);
        match connect(model, &configured, &catalog, &self.env, key) {
            Ok(provider) => Ok(Arc::new(provider)),
            Err(why) => Err(why.to_string()),
        }
    }
}

impl ModelSource for AnyModel {
    fn connect<'a>(&'a self, model: &'a ModelId) -> Connecting<'a> {
        Box::pin(self.reach(model))
    }
}
