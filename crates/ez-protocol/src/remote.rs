//! Remote phone pairing types and wire envelope shared between `ez-server` and mobile clients.

use serde::{Deserialize, Serialize};

use crate::action::UiAction;
use crate::update::UiUpdate;

/// Current version of the remote pairing QR payload and WebSocket envelope.
pub const REMOTE_WIRE: u32 = 1;

/// Metadata for one paired mobile device (its secret token stays in the OS keychain).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDevice {
    /// Stable unique device identifier (e.g. `dev-1`).
    pub id: String,
    /// User-visible device name (e.g. `iPhone 16 Pro` or `Pixel 9`).
    pub name: String,
    /// RFC 3339 timestamp when paired.
    pub created_at: String,
    /// RFC 3339 timestamp of the last authenticated connection, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
}

/// Information encoded into a single-use `ez pair` QR code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairPayload {
    /// Protocol version (`REMOTE_WIRE`).
    pub version: u32,
    /// Reachable LAN, Tailscale, or relay host address.
    pub host: String,
    /// Listener TCP port.
    pub port: u16,
    /// Single-use pairing code that expires after one exchange or timeout.
    pub code: String,
    /// Host fingerprint shown on both desktop and phone so the user can verify identity.
    pub fingerprint: String,
}

impl PairPayload {
    /// Formats the payload as an `ezcode://pair?...` URI for QR rendering.
    pub fn to_uri(&self) -> String {
        format!(
            "ezcode://pair?v={}&host={}&port={}&code={}&fp={}",
            self.version, self.host, self.port, self.code, self.fingerprint
        )
    }

    /// Parses an `ezcode://pair?...` URI back into a [`PairPayload`].
    pub fn from_uri(uri: &str) -> Option<Self> {
        let query = uri.trim().strip_prefix("ezcode://pair?")?;
        let (mut version, mut host, mut port, mut code, mut fp) = (None, None, None, None, None);
        for part in query.split('&') {
            let (k, v) = part.split_once('=')?;
            match k {
                "v" => version = v.parse().ok(),
                "host" => host = Some(v.to_owned()),
                "port" => port = v.parse().ok(),
                "code" => code = Some(v.to_owned()),
                "fp" => fp = Some(v.to_owned()),
                _ => {}
            }
        }
        Some(Self {
            version: version?,
            host: host.filter(|h| !h.is_empty())?,
            port: port?,
            code: code.filter(|c| !c.is_empty())?,
            fingerprint: fp.filter(|f| !f.is_empty())?,
        })
    }
}

/// JSON message frame sent over the authenticated mobile WebSocket (`/v1/mobile/ws`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RemoteEnvelope {
    /// Exchanges a single-use pairing code for a per-device secret token.
    Pair {
        /// Single-use pairing code from the QR or terminal.
        code: String,
        /// Friendly name of the phone.
        device_name: String,
    },
    /// Pairing succeeded; phone stores `device_id` and `token` in secure storage.
    Paired {
        /// Assigned device id.
        device_id: String,
        /// Per-device revocable bearer token.
        token: String,
        /// Host computer display name.
        host_name: String,
    },
    /// Authenticates a returning paired phone on a new socket.
    Hello {
        /// Paired device id.
        device_id: String,
        /// Per-device revocable bearer token.
        token: String,
    },
    /// Server confirmed the phone's identity and subscribed it to live updates.
    Welcome {
        /// Host computer display name.
        host_name: String,
        /// Protocol version.
        wire: u32,
    },
    /// Action sent from the phone to the host (reuses the exact `UiAction` contract).
    Action {
        /// Window action payload.
        action: UiAction,
    },
    /// Live update pushed from the host to the phone (reuses the exact `UiUpdate` contract).
    Update {
        /// Window update payload.
        update: UiUpdate,
    },
    /// Keepalive ping.
    Ping,
    /// Keepalive pong.
    Pong,
    /// Refusal or protocol error.
    Error {
        /// Plain explanation shown on the phone.
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::{PairPayload, REMOTE_WIRE};

    #[test]
    fn pair_uri_round_trips() {
        let payload = PairPayload {
            version: REMOTE_WIRE,
            host: "192.168.1.42".to_owned(),
            port: 49210,
            code: "abc123xyz".to_owned(),
            fingerprint: "9f3a1b2c".to_owned(),
        };
        let uri = payload.to_uri();
        assert_eq!(PairPayload::from_uri(&uri), Some(payload));
        assert_eq!(PairPayload::from_uri("https://example.com"), None);
    }
}
