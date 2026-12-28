//! `Content-Length` framing for JSON-RPC messages over async streams.

use std::fmt;
use std::io;

use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Maximum allowed size of one message body in bytes (64 MiB).
pub(crate) const MAX_MESSAGE_BYTES: usize = 64 * 1024 * 1024;
/// Maximum allowed size of the header block before the blank line in bytes (8 KiB).
pub(crate) const MAX_HEADER_BYTES: usize = 8 * 1024;

/// Why reading or writing a framed LSP message failed.
#[derive(Debug)]
pub(crate) enum MessageError {
    /// The stream ended cleanly at a message boundary.
    Eof,
    /// The stream ended mid-header or mid-body.
    UnexpectedEof,
    /// An I/O error occurred.
    Io(io::Error),
    /// The header block exceeded [`MAX_HEADER_BYTES`].
    HeaderTooLarge,
    /// The header block was malformed or lacked `Content-Length`.
    InvalidHeader(String),
    /// The declared or serialized body exceeded [`MAX_MESSAGE_BYTES`].
    MessageTooLarge(usize),
    /// The message body was not valid JSON.
    InvalidJson(serde_json::Error),
}

impl fmt::Display for MessageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Eof => f.write_str("closed the connection"),
            Self::UnexpectedEof => f.write_str("closed the connection mid-message"),
            Self::Io(error) => write!(f, "connection failed: {error}"),
            Self::HeaderTooLarge => f.write_str("sent a header that was too large"),
            Self::InvalidHeader(reason) => write!(f, "sent an invalid header ({reason})"),
            Self::MessageTooLarge(size) => write!(f, "sent a message that was too large ({size} bytes)"),
            Self::InvalidJson(error) => write!(f, "sent invalid JSON ({error})"),
        }
    }
}

impl std::error::Error for MessageError {}

/// Reads one `Content-Length`-framed JSON-RPC message from `reader`.
pub(crate) async fn read_message<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<Value, MessageError> {
    let length = read_content_length(reader).await?;
    let mut body = vec![0_u8; length];
    if let Err(error) = reader.read_exact(&mut body).await {
        return Err(if error.kind() == io::ErrorKind::UnexpectedEof {
            MessageError::UnexpectedEof
        } else {
            MessageError::Io(error)
        });
    }
    serde_json::from_slice(&body).map_err(MessageError::InvalidJson)
}

/// Writes one JSON-RPC message with a `Content-Length` header to `writer`.
pub(crate) async fn write_message<W: AsyncWrite + Unpin>(writer: &mut W, value: &Value) -> Result<(), MessageError> {
    let body = serde_json::to_vec(value).map_err(MessageError::InvalidJson)?;
    if body.len() > MAX_MESSAGE_BYTES {
        return Err(MessageError::MessageTooLarge(body.len()));
    }
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer.write_all(header.as_bytes()).await.map_err(MessageError::Io)?;
    writer.write_all(&body).await.map_err(MessageError::Io)?;
    writer.flush().await.map_err(MessageError::Io)?;
    Ok(())
}

async fn read_content_length<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<usize, MessageError> {
    let mut total = 0_usize;
    let mut content_length = None;
    loop {
        let Some(line) = read_header_line(reader, &mut total).await? else {
            return Err(MessageError::Eof);
        };
        let trimmed = line
            .strip_suffix("\r\n")
            .or_else(|| line.strip_suffix('\n'))
            .unwrap_or(&line);
        if trimmed.is_empty() {
            return content_length.ok_or_else(|| MessageError::InvalidHeader("missing Content-Length".to_owned()));
        }
        let Some((name, raw_value)) = trimmed.split_once(':') else {
            return Err(MessageError::InvalidHeader("missing colon".to_owned()));
        };
        if !name.trim().eq_ignore_ascii_case("content-length") {
            continue;
        }
        let parsed = raw_value
            .trim()
            .parse::<usize>()
            .map_err(|_| MessageError::InvalidHeader("invalid Content-Length".to_owned()))?;
        if parsed > MAX_MESSAGE_BYTES {
            return Err(MessageError::MessageTooLarge(parsed));
        }
        if let Some(existing) = content_length
            && existing != parsed
        {
            return Err(MessageError::InvalidHeader("conflicting Content-Length".to_owned()));
        }
        content_length = Some(parsed);
    }
}

async fn read_header_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    total: &mut usize,
) -> Result<Option<String>, MessageError> {
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf().await.map_err(MessageError::Io)?;
        if available.is_empty() {
            if *total == 0 && line.is_empty() {
                return Ok(None);
            }
            return Err(MessageError::UnexpectedEof);
        }
        let newline = available.iter().position(|&byte| byte == b'\n');
        let take = newline.map_or(available.len(), |idx| idx + 1);
        let next_total = total.saturating_add(take);
        if next_total > MAX_HEADER_BYTES {
            return Err(MessageError::HeaderTooLarge);
        }
        line.extend_from_slice(&available[..take]);
        *total = next_total;
        reader.consume(take);
        if newline.is_some() {
            let text =
                String::from_utf8(line).map_err(|_| MessageError::InvalidHeader("header is not UTF-8".to_owned()))?;
            return Ok(Some(text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::BufReader;

    #[tokio::test]
    async fn reads_message_split_across_tiny_reads() -> Result<(), Box<dyn std::error::Error>> {
        let (client, mut server) = tokio::io::duplex(64);
        let expected = json!({ "jsonrpc": "2.0", "method": "test", "params": { "a": "hällo" } });
        let body = serde_json::to_vec(&expected)?;
        let frame = format!(
            "Content-Type: application/vscode-jsonrpc; charset=utf-8\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let mut all = frame.into_bytes();
        all.extend_from_slice(&body);

        let writer = tokio::spawn(async move {
            for chunk in all.chunks(3) {
                if server.write_all(chunk).await.is_err() {
                    break;
                }
                tokio::task::yield_now().await;
            }
        });

        let mut reader = BufReader::new(client);
        let got = read_message(&mut reader).await?;
        assert_eq!(got, expected);
        assert!(matches!(read_message(&mut reader).await, Err(MessageError::Eof)));
        writer.await?;
        Ok(())
    }

    #[tokio::test]
    async fn rejects_oversized_header_and_body() {
        let (client, mut server) = tokio::io::duplex(16 * 1024);
        let giant_header = vec![b'X'; MAX_HEADER_BYTES + 1];
        let writer = tokio::spawn(async move {
            let _ = server.write_all(&giant_header).await;
        });
        let mut reader = BufReader::new(client);
        assert!(matches!(
            read_message(&mut reader).await,
            Err(MessageError::HeaderTooLarge)
        ));
        let _ = writer.await;

        let (client, mut server) = tokio::io::duplex(128);
        let frame = format!("Content-Length: {}\r\n\r\n", MAX_MESSAGE_BYTES + 1);
        let writer = tokio::spawn(async move {
            let _ = server.write_all(frame.as_bytes()).await;
        });
        let mut reader = BufReader::new(client);
        assert!(matches!(
            read_message(&mut reader).await,
            Err(MessageError::MessageTooLarge(_))
        ));
        let _ = writer.await;
    }

    #[tokio::test]
    async fn rejects_invalid_json_and_missing_length() {
        let (client, mut server) = tokio::io::duplex(128);
        let writer = tokio::spawn(async move {
            let _ = server.write_all(b"Content-Length: 4\r\n\r\n{bad").await;
        });
        let mut reader = BufReader::new(client);
        assert!(matches!(
            read_message(&mut reader).await,
            Err(MessageError::InvalidJson(_))
        ));
        let _ = writer.await;

        let (client, mut server) = tokio::io::duplex(128);
        let writer = tokio::spawn(async move {
            let _ = server.write_all(b"Content-Type: text/plain\r\n\r\n").await;
        });
        let mut reader = BufReader::new(client);
        assert!(matches!(
            read_message(&mut reader).await,
            Err(MessageError::InvalidHeader(_))
        ));
        let _ = writer.await;
    }
}
