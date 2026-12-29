//! Keys for a window that has no terminal: it types them, and this process, which reads the keychain, keeps them.

use std::sync::PoisonError;

use ez_protocol::{UiAction, UiUpdate};

use crate::host::{Host, Msg, WindowId};
use crate::new_key::{save_key, try_key};

impl Host {
    /// Asks a provider whether it takes a key, and tells the window. `address` is where it answers when the user
    /// has just written that.
    pub(super) fn check_key(
        &self,
        window: WindowId,
        number: u64,
        provider: String,
        address: Option<String>,
        key: String,
    ) {
        let Some(window) = self.windows.get(&window) else {
            return;
        };
        let updates = window.updates.clone();
        let mut configured = window.configured.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(address) = address {
            configured.set_address(&provider, &address);
        }
        tokio::spawn(async move {
            let said = try_key(&provider, &key, &configured).await;
            let _ = updates.send(UiUpdate::KeyChecked(number, said));
        });
    }

    /// Puts a key into the keychain, tells the window, and looks again for what can be used.
    pub(super) fn save_key(&self, window: WindowId, provider: String, key: String) {
        let Some(open) = self.windows.get(&window) else {
            return;
        };
        let (updates, own) = (open.updates.clone(), self.own.clone());
        tokio::task::spawn_blocking(move || {
            let failed = save_key(&provider, &key).err().map(|error| error.to_string());
            let kept = failed.is_none();
            let _ = updates.send(UiUpdate::KeySaved { provider, failed });
            if kept {
                let _ = own.send(Msg::Act(window, UiAction::RerunDoctor));
            }
        });
    }
}
