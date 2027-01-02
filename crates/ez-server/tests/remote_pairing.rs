//! End-to-end integration tests for the opt-in remote WebSocket pairing and revocation flow.

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use ez_core::secrets::MemoryStore;
use ez_protocol::{CrewAsk, CrewNews, PairPayload, REMOTE_WIRE, RemoteEnvelope, UiAction, UiUpdate};
use ez_server::{PairRegistry, RemoteServer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

type Checked<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct WsClient {
    stream: TcpStream,
}

impl WsClient {
    async fn connect(addr: SocketAddr, path: &str) -> io::Result<(Self, String)> {
        let mut stream = TcpStream::connect(addr).await?;
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await?;
        let mut buf = Vec::new();
        let mut byte = [0u8; 1];
        while !buf.ends_with(b"\r\n\r\n") {
            let n = stream.read(&mut byte).await?;
            if n == 0 {
                break;
            }
            buf.push(byte[0]);
        }
        let header = String::from_utf8_lossy(&buf).into_owned();
        Ok((Self { stream }, header))
    }

    async fn send_env(&mut self, env: &RemoteEnvelope) -> Checked {
        let text = serde_json::to_string(env)?;
        let payload = text.as_bytes();
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let mut frame = Vec::with_capacity(payload.len() + 14);
        frame.push(0x81);
        if payload.len() < 126 {
            frame.push(0x80 | payload.len() as u8);
        } else if payload.len() <= usize::from(u16::MAX) {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            frame.push(b ^ mask[i % 4]);
        }
        self.stream.write_all(&frame).await?;
        Ok(())
    }

    async fn recv_env(&mut self) -> io::Result<Option<RemoteEnvelope>> {
        let mut head = [0u8; 2];
        match self.stream.read_exact(&mut head).await {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(err) => return Err(err),
        }
        let opcode = head[0] & 0x0f;
        let mut len = u64::from(head[1] & 0x7f);
        if len == 126 {
            let mut ext = [0u8; 2];
            self.stream.read_exact(&mut ext).await?;
            len = u64::from(u16::from_be_bytes(ext));
        } else if len == 127 {
            let mut ext = [0u8; 8];
            self.stream.read_exact(&mut ext).await?;
            len = u64::from_be_bytes(ext);
        }
        let mut payload = vec![0u8; len as usize];
        self.stream.read_exact(&mut payload).await?;
        if opcode == 0x8 {
            return Ok(None);
        }
        let env = serde_json::from_slice(&payload).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(Some(env))
    }

    async fn recv_until<F>(&mut self, mut pred: F) -> Checked<RemoteEnvelope>
    where
        F: FnMut(&RemoteEnvelope) -> bool,
    {
        let deadline = Duration::from_secs(5);
        tokio::time::timeout(deadline, async {
            while let Some(env) = self.recv_env().await? {
                if pred(&env) {
                    return Ok::<RemoteEnvelope, Box<dyn std::error::Error>>(env);
                }
            }
            Err("socket closed before expected message".into())
        })
        .await?
    }
}

#[tokio::test]
async fn unpaired_client_is_rejected_and_single_use_code_pairs_once() -> Checked {
    let store = Arc::new(MemoryStore::default());
    let registry = PairRegistry::new(store, "workstation");
    let server = RemoteServer::bind("127.0.0.1:0", registry.clone()).await?;

    // Unknown WebSocket path gets HTTP 404.
    let (_, bad_path_hdr) = WsClient::connect(server.addr, "/wrong").await?;
    assert!(bad_path_hdr.starts_with("HTTP/1.1 404"));

    // Unpaired Hello is rejected with Error and closed.
    let (mut stranger, hdr) = WsClient::connect(server.addr, "/v1/mobile/ws").await?;
    assert!(hdr.starts_with("HTTP/1.1 101"));
    stranger
        .send_env(&RemoteEnvelope::Hello {
            device_id: "dev-ghost".to_owned(),
            token: "fake-token".to_owned(),
        })
        .await?;
    let err = stranger.recv_env().await?;
    assert!(matches!(err, Some(RemoteEnvelope::Error { .. })));
    assert!(stranger.recv_env().await?.is_none());

    // Action before auth is also rejected.
    let (mut unauth, _) = WsClient::connect(server.addr, "/v1/mobile/ws").await?;
    unauth.send_env(&RemoteEnvelope::Ping).await?;
    assert!(matches!(unauth.recv_env().await?, Some(RemoteEnvelope::Error { .. })));
    assert!(unauth.recv_env().await?.is_none());

    // Single-use pairing code succeeds once, returns bearer token, and fails on reuse.
    let payload = registry.start_pairing("127.0.0.1", server.addr.port());
    let uri = payload.to_uri();
    assert!(uri.starts_with("ezcode://pair?v=1&"));
    assert_eq!(PairPayload::from_uri(&uri), Some(payload.clone()));

    let (mut phone, _) = WsClient::connect(server.addr, "/v1/mobile/ws").await?;
    phone
        .send_env(&RemoteEnvelope::Pair {
            code: payload.code.clone(),
            device_name: "Pixel 9".to_owned(),
        })
        .await?;
    let paired = phone.recv_env().await?;
    let (device_id, token) = match paired {
        Some(RemoteEnvelope::Paired {
            device_id,
            token,
            host_name,
        }) => {
            assert_eq!(host_name, "workstation");
            assert!(!token.is_empty());
            (device_id, token)
        }
        other => return Err(format!("expected Paired, got {other:?}").into()),
    };

    // Reusing the same code fails immediately.
    let (mut replay, _) = WsClient::connect(server.addr, "/v1/mobile/ws").await?;
    replay
        .send_env(&RemoteEnvelope::Pair {
            code: payload.code,
            device_name: "Clone".to_owned(),
        })
        .await?;
    assert!(matches!(replay.recv_env().await?, Some(RemoteEnvelope::Error { .. })));
    assert!(replay.recv_env().await?.is_none());

    // Paired client authenticates with Hello, exchanges Ping/Pong + Action/Update, and revocation kicks it immediately.
    drop(phone);
    let (mut authed, _) = WsClient::connect(server.addr, "/v1/mobile/ws").await?;
    authed
        .send_env(&RemoteEnvelope::Hello {
            device_id: device_id.clone(),
            token: token.clone(),
        })
        .await?;
    let welcome = authed.recv_env().await?;
    assert!(matches!(
        welcome,
        Some(RemoteEnvelope::Welcome { host_name, wire }) if host_name == "workstation" && wire == REMOTE_WIRE
    ));

    authed.send_env(&RemoteEnvelope::Ping).await?;
    let pong = authed.recv_until(|env| matches!(env, RemoteEnvelope::Pong)).await?;
    assert!(matches!(pong, RemoteEnvelope::Pong));

    let empty_project = std::env::temp_dir().join(format!("ez-remote-ws-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&empty_project);
    authed
        .send_env(&RemoteEnvelope::Action {
            action: UiAction::Crew(empty_project.clone(), CrewAsk::List),
        })
        .await?;
    let crew_update = authed
        .recv_until(|env| {
            matches!(
                env,
                RemoteEnvelope::Update {
                    update: UiUpdate::Crew(_, _)
                }
            )
        })
        .await?;
    assert!(matches!(
        crew_update,
        RemoteEnvelope::Update {
            update: UiUpdate::Crew(_, CrewNews::List { .. })
        }
    ));

    // Revoking immediately disconnects the live socket and rejects subsequent Hello attempts.
    assert!(registry.revoke_device(&device_id)?);
    let closed = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match authed.recv_env().await {
                Ok(None) | Err(_) => return true,
                Ok(Some(_)) => {}
            }
        }
    })
    .await?;
    assert!(closed, "revoked live socket must disconnect immediately");

    let (mut returning, _) = WsClient::connect(server.addr, "/v1/mobile/ws").await?;
    returning.send_env(&RemoteEnvelope::Hello { device_id, token }).await?;
    assert!(matches!(
        returning.recv_env().await?,
        Some(RemoteEnvelope::Error { .. })
    ));
    assert!(returning.recv_env().await?.is_none());

    let _ = std::fs::remove_dir_all(&empty_project);
    server.shutdown().await;
    Ok(())
}
