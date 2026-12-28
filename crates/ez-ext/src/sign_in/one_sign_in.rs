//! The sign-in for one server, as the MCP library reads, renews and deletes it.

use std::fs::File;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rmcp::transport::auth::{AuthError, CredentialRefreshGuard, CredentialStore, StoredCredentials};
use serde::{Deserialize, Serialize};

use super::kept::{SignIns, lock, name};

type Later<'f, T> = Pin<Box<dyn Future<Output = Result<T, AuthError>> + Send + 'f>>;

/// What the keychain holds for one server.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Kept {
    address: String,
    pub(crate) credentials: StoredCredentials,
    /// The secret of the program itself, for a server that gave it one.
    pub(crate) client_secret: Option<String>,
}

/// The sign-in for one server, as the MCP library asks for it.
#[derive(Clone)]
pub(crate) struct OneSignIn {
    all: SignIns,
    address: String,
    name: String,
    client_secret: Arc<Mutex<Option<String>>>,
    /// What was read or written last, so that not every request opens the keychain.
    known: Arc<Mutex<Option<Kept>>>,
    /// Whether this one holds the lock, while the library renews the key.
    locked: Arc<AtomicBool>,
}

impl OneSignIn {
    /// The sign-in for the server at this address.
    pub(crate) fn at(all: &SignIns, address: &str) -> Self {
        Self {
            all: all.clone(),
            address: address.to_owned(),
            name: name(address),
            client_secret: Arc::default(),
            known: Arc::default(),
            locked: Arc::default(),
        }
    }

    /// Reads it from the keychain.
    pub(crate) async fn read(&self) -> Result<Option<Kept>, AuthError> {
        let kept = self
            .with_lock(|one| {
                if !one.all.listed().contains_key(&one.name) {
                    return Ok(None);
                }
                let text = one.all.read(&one.name)?;
                let kept = text.and_then(|text| serde_json::from_str::<Kept>(&text).ok());
                Ok(kept.filter(|kept| kept.address == one.address))
            })
            .await?;
        lock(&self.known).clone_from(&kept);
        *lock(&self.client_secret) = kept.as_ref().and_then(|kept| kept.client_secret.clone());
        Ok(kept)
    }

    /// Whether the keychain answers at all, before the user is sent to a browser.
    pub(crate) async fn try_keychain(&self) -> Result<(), AuthError> {
        self.with_lock(|one| one.all.read(&one.name).map(|_| ())).await
    }

    /// The secret that is kept together with the next key.
    pub(crate) fn set_client_secret(&self, secret: Option<String>) {
        *lock(&self.client_secret) = secret;
    }

    /// Notes that the user has just signed in.
    pub(crate) async fn note(&self) -> Result<(), AuthError> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        self.with_lock(move |one| {
            let noted = one.all.note(&one.name, Some(now.as_millis().to_string()));
            noted.map_err(|error| error.to_string())
        })
        .await
    }

    /// Does work that can wait for a password or another window, away from the threads that must not.
    async fn with_lock<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Self) -> Result<T, String> + Send + 'static,
    ) -> Result<T, AuthError> {
        let one = self.clone();
        let done = tokio::task::spawn_blocking(move || {
            let _held = if one.locked.load(Ordering::Acquire) {
                None
            } else {
                Some(one.all.lock().map_err(|error| error.to_string())?)
            };
            work(&one)
        });
        done.await
            .map_err(|error| error.to_string())
            .and_then(|done| done)
            .map_err(AuthError::CredentialStoreError)
    }
}

impl CredentialStore for OneSignIn {
    fn load<'a, 'f>(&'a self) -> Later<'f, Option<StoredCredentials>>
    where
        'a: 'f,
        Self: 'f,
    {
        Box::pin(async move {
            let known = lock(&self.known).clone();
            let kept = match known {
                Some(kept) if !self.locked.load(Ordering::Acquire) => Some(kept),
                // Another window may have renewed it, and the key it was renewed with counts once.
                _ => self.read().await?,
            };
            Ok(kept.map(|kept| kept.credentials))
        })
    }

    fn save<'a, 'f>(&'a self, credentials: StoredCredentials) -> Later<'f, ()>
    where
        'a: 'f,
        Self: 'f,
    {
        Box::pin(async move {
            let kept = Kept {
                address: self.address.clone(),
                credentials,
                client_secret: lock(&self.client_secret).clone(),
            };
            let text = serde_json::to_string(&kept).map_err(|error| AuthError::InternalError(error.to_string()))?;
            *lock(&self.known) = Some(kept);
            self.with_lock(move |one| one.all.write(&one.name, &one_word(&text)))
                .await
        })
    }

    fn clear<'a, 'f>(&'a self) -> Later<'f, ()>
    where
        'a: 'f,
        Self: 'f,
    {
        Box::pin(async move {
            *lock(&self.known) = None;
            self.with_lock(|one| {
                one.all.erase_from(&one.name, 1)?;
                one.all.note(&one.name, None).map_err(|error| error.to_string())
            })
            .await
        })
    }

    fn on_refresh_token_rejected<'a, 'c, 'f>(&'a self, _: &'c StoredCredentials) -> Later<'f, ()>
    where
        'a: 'f,
        'c: 'f,
        Self: 'f,
    {
        self.clear()
    }

    fn acquire_refresh_guard<'a, 'f>(&'a self) -> Later<'f, Option<CredentialRefreshGuard>>
    where
        'a: 'f,
        Self: 'f,
    {
        Box::pin(async move {
            let all = self.all.clone();
            let file = tokio::task::spawn_blocking(move || all.lock()).await;
            let file = file
                .map_err(|error| error.to_string())
                .and_then(|file| file.map_err(|error| error.to_string()))
                .map_err(AuthError::CredentialStoreError)?;
            self.locked.store(true, Ordering::Release);
            Ok(Some(CredentialRefreshGuard::new(Held {
                _file: file,
                locked: Arc::clone(&self.locked),
            })))
        })
    }
}

/// The lock, for as long as a renewal takes.
struct Held {
    _file: File,
    locked: Arc<AtomicBool>,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.locked.store(false, Ordering::Release);
    }
}

/// The same JSON without spaces and with ASCII only: the keychain tools trim the one and encode the other.
fn one_word(json: &str) -> String {
    let mut text = String::with_capacity(json.len());
    for ch in json.chars() {
        if ch.is_ascii_graphic() {
            text.push(ch);
        } else {
            for unit in ch.encode_utf16(&mut [0; 2]) {
                text.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::one_word;

    #[test]
    fn text_for_the_keychain_is_one_word_and_reads_the_same() -> Result<(), serde_json::Error> {
        let value = serde_json::json!({ "scope": "read write", "name": "Zo\u{eb} \u{1f600}" });
        let word = one_word(&value.to_string());
        assert!(word.chars().all(|ch| ch.is_ascii_graphic()), "{word}");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&word)?, value);
        Ok(())
    }
}
