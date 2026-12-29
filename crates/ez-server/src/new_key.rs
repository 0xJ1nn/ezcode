//! A key the user has just typed: tried at its provider, then put into the keychain.

use ez_core::secrets::{KeychainStore, SecretError, SecretStore};
use ez_models::{Catalog, check_key, default_catalog_cache_path};
use ez_protocol::{KeyCheck, ModelId};

use crate::provider_key::key_allowed;
use crate::providers::{Configured, target};
use crate::saved_keys::remember_key;

/// Asks the provider whether it takes the key, which is saved nowhere yet.
pub async fn try_key(provider: &str, key: &str, configured: &Configured) -> KeyCheck {
    let catalog = Catalog::load(default_catalog_cache_path().as_deref(), None);
    // The key belongs to the provider, so no model is named.
    let anything = ModelId {
        provider: provider.to_owned(),
        id: String::new(),
    };
    let (address, format) = match target(&anything, configured, &catalog) {
        Ok((address, format)) => (address.unwrap_or_default(), format),
        Err(reason) => return KeyCheck::Unknown(reason.to_string()),
    };
    if !address.is_empty() && !key_allowed(&address) {
        return KeyCheck::Unknown("a key does not go over plain http; use https".to_owned());
    }
    check_key(provider, format, &address, key).await
}

/// Puts a key into the keychain, which can ask the user for a password. It blocks until that is answered.
pub fn save_key(provider: &str, key: &str) -> Result<(), SecretError> {
    KeychainStore.set(provider, key)?;
    // Without the note the key still works. Only the list of providers may not show it.
    let _ = remember_key(provider);
    Ok(())
}
