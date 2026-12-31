//! Opt-in phone pairing registry and live WebSocket gate: single-use codes, per-device revocable tokens.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use ez_core::secrets::{SecretError, SecretStore};
use ez_protocol::remote::{PairPayload, PairedDevice, REMOTE_WIRE, RemoteEnvelope};
use tokio::net::TcpStream;
use tokio_util::sync::CancellationToken;

use crate::remote_ws::{accept_ws, read_text, write_text};

/// Lifetime of a single-use pairing code before it expires automatically.
const PAIR_CODE_TIMEOUT: Duration = Duration::from_secs(300);
/// Keychain account storing the JSON list of paired device metadata.
const DEVICES_ACCOUNT: &str = "pair:devices";

struct PendingCode {
    code: String,
    expires_at: Instant,
}

#[derive(Default)]
struct State {
    pending: Option<PendingCode>,
    live_tokens: BTreeMap<String, CancellationToken>,
    next_num: u64,
}

/// Manages single-use pairing codes, per-device keychain tokens, and live revocation.
#[derive(Clone)]
pub struct PairRegistry {
    store: Arc<dyn SecretStore>,
    host_name: String,
    fingerprint: String,
    state: Arc<Mutex<State>>,
}

impl PairRegistry {
    /// Creates a pairing registry backed by `store` (OS keychain in production, `MemoryStore` in tests).
    pub fn new(store: Arc<dyn SecretStore>, host_name: impl Into<String>) -> Self {
        let host_name = host_name.into();
        let fingerprint = random_hex(4);
        Self {
            store,
            host_name,
            fingerprint,
            state: Arc::new(Mutex::new(State::default())),
        }
    }

    /// Generates a fresh single-use pairing code and QR payload valid for 5 minutes.
    pub fn start_pairing(&self, host: impl Into<String>, port: u16) -> PairPayload {
        let code = random_hex(12);
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.pending = Some(PendingCode {
            code: code.clone(),
            expires_at: Instant::now() + PAIR_CODE_TIMEOUT,
        });
        PairPayload {
            version: REMOTE_WIRE,
            host: host.into(),
            port,
            code,
            fingerprint: self.fingerprint.clone(),
        }
    }

    /// Atomically consumes a valid single-use pairing code and issues a revocable per-device token.
    pub fn exchange_code(&self, code: &str, device_name: &str) -> Result<(PairedDevice, String), String> {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(pending) = guard.pending.take() else {
            return Err("no active pairing code; run `ez pair` on your computer".to_owned());
        };
        if Instant::now() > pending.expires_at {
            return Err("pairing code expired; run `ez pair` again".to_owned());
        }
        if !constant_time_eq(pending.code.as_bytes(), code.trim().as_bytes()) {
            // Put back only on typo? No — single-use security: invalidate immediately on mismatch to block guessing.
            return Err("invalid pairing code; generate a new code with `ez pair`".to_owned());
        }
        guard.next_num += 1;
        let id = format!("dev-{}-{}", guard.next_num, random_hex(3));
        drop(guard);

        let token = random_hex(32);
        let device = PairedDevice {
            id: id.clone(),
            name: if device_name.trim().is_empty() {
                "Phone".to_owned()
            } else {
                device_name.trim().to_owned()
            },
            created_at: ez_core::clock::rfc3339_now(),
            last_seen: Some(ez_core::clock::rfc3339_now()),
        };
        self.store
            .set(&token_account(&id), &token)
            .map_err(|error| error.to_string())?;
        let mut devices = self.list_devices().map_err(|error| error.to_string())?;
        devices.push(device.clone());
        self.save_devices(&devices).map_err(|error| error.to_string())?;
        Ok((device, token))
    }

    /// Verifies a returning phone's `(device_id, token)` against the keychain.
    pub fn verify_device(&self, device_id: &str, token: &str) -> bool {
        let Ok(Some(saved)) = self.store.get(&token_account(device_id)) else {
            return false;
        };
        !saved.is_empty() && constant_time_eq(saved.as_bytes(), token.as_bytes())
    }

    /// Lists all paired devices (without exposing their tokens).
    pub fn list_devices(&self) -> Result<Vec<PairedDevice>, SecretError> {
        let Some(raw) = self.store.get(DEVICES_ACCOUNT)? else {
            return Ok(Vec::new());
        };
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    }

    /// Revokes `device_id` immediately: deletes its keychain token and drops any live socket.
    pub fn revoke_device(&self, device_id: &str) -> Result<bool, SecretError> {
        let mut devices = self.list_devices()?;
        let before = devices.len();
        devices.retain(|d| d.id != device_id);
        let removed = devices.len() != before;
        self.save_devices(&devices)?;
        let _ = self.store.delete(&token_account(device_id));
        if let Some(cancel) = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .live_tokens
            .remove(device_id)
        {
            cancel.cancel();
        }
        Ok(removed)
    }

    /// Registers a cancellation token for a live phone connection so revocation kicks it immediately.
    pub fn register_live(&self, device_id: &str) -> CancellationToken {
        let token = CancellationToken::new();
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(old) = guard.live_tokens.insert(device_id.to_owned(), token.clone()) {
            old.cancel();
        }
        token
    }

    /// Handles the initial authentication or pairing handshake on an incoming mobile WebSocket.
    pub async fn authenticate_socket(&self, stream: &mut TcpStream) -> Result<(String, CancellationToken), String> {
        accept_ws(stream).await.map_err(|error| error.to_string())?;
        let Some(first) = read_text(stream).await.map_err(|error| error.to_string())? else {
            return Err("closed before handshake".to_owned());
        };
        let env: RemoteEnvelope = serde_json::from_str(&first).map_err(|error| error.to_string())?;
        match env {
            RemoteEnvelope::Pair { code, device_name } => match self.exchange_code(&code, &device_name) {
                Ok((device, token)) => {
                    let reply = RemoteEnvelope::Paired {
                        device_id: device.id.clone(),
                        token,
                        host_name: self.host_name.clone(),
                    };
                    send_envelope(stream, &reply).await?;
                    let live = self.register_live(&device.id);
                    Ok((device.id, live))
                }
                Err(message) => {
                    let _ = send_envelope(
                        stream,
                        &RemoteEnvelope::Error {
                            message: message.clone(),
                        },
                    )
                    .await;
                    Err(message)
                }
            },
            RemoteEnvelope::Hello { device_id, token } => {
                if !self.verify_device(&device_id, &token) {
                    let message = "unrecognized or revoked device".to_owned();
                    let _ = send_envelope(
                        stream,
                        &RemoteEnvelope::Error {
                            message: message.clone(),
                        },
                    )
                    .await;
                    return Err(message);
                }
                let reply = RemoteEnvelope::Welcome {
                    host_name: self.host_name.clone(),
                    wire: REMOTE_WIRE,
                };
                send_envelope(stream, &reply).await?;
                let live = self.register_live(&device_id);
                Ok((device_id, live))
            }
            _ => {
                let message = "expected `pair` or `hello` as first message".to_owned();
                let _ = send_envelope(
                    stream,
                    &RemoteEnvelope::Error {
                        message: message.clone(),
                    },
                )
                .await;
                Err(message)
            }
        }
    }

    fn save_devices(&self, devices: &[PairedDevice]) -> Result<(), SecretError> {
        let json = serde_json::to_string(devices).unwrap_or_else(|_| "[]".to_owned());
        self.store.set(DEVICES_ACCOUNT, &json)
    }
}

/// Serializes and writes one [`RemoteEnvelope`] text frame to `stream`.
pub async fn send_envelope(stream: &mut TcpStream, env: &RemoteEnvelope) -> Result<(), String> {
    let text = serde_json::to_string(env).map_err(|error| error.to_string())?;
    write_text(stream, &text).await.map_err(|error| error.to_string())
}

fn token_account(device_id: &str) -> String {
    format!("pair:token:{device_id}")
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn random_hex(bytes: usize) -> String {
    let mut out = String::with_capacity(bytes * 2);
    let mut idx: u64 = 0;
    while out.len() < bytes * 2 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(idx);
        out.push_str(&format!("{:016x}", h.finish()));
        idx = idx.wrapping_add(1);
    }
    out.truncate(bytes * 2);
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ez_core::secrets::MemoryStore;

    use super::PairRegistry;

    #[test]
    fn single_use_code_pairs_once_and_revocation_blocks_immediately() -> Result<(), String> {
        let store = Arc::new(MemoryStore::default());
        let reg = PairRegistry::new(store, "workstation");
        let payload = reg.start_pairing("127.0.0.1", 49210);
        let (device, token) = reg.exchange_code(&payload.code, "Pixel 9")?;
        assert!(reg.verify_device(&device.id, &token));
        // Used code opens nothing.
        assert!(reg.exchange_code(&payload.code, "Stranger").is_err());
        // Stranger token gets nothing.
        assert!(!reg.verify_device(&device.id, "wrong-token"));
        // Revocation cancels live socket and invalidates token immediately.
        let live = reg.register_live(&device.id);
        assert!(!live.is_cancelled());
        assert!(reg.revoke_device(&device.id).map_err(|e| e.to_string())?);
        assert!(live.is_cancelled());
        assert!(!reg.verify_device(&device.id, &token));
        Ok(())
    }
}
