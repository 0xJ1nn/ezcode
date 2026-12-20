//! Shared server-sent events (SSE) framing for streaming model adapters.

/// One decoded SSE event containing its optional `event:` name and joined `data:` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SseEvent {
    /// Value of the `event:` field when present.
    pub(crate) event: Option<String>,
    /// Joined `data:` payload lines.
    pub(crate) data: String,
}

/// Incremental SSE line parser handling CRLF, LF, multi-line `data:`, and comments.
#[derive(Debug, Default)]
pub(crate) struct SseParser {
    buffer: Vec<u8>,
    event: Option<String>,
    data: String,
}

impl SseParser {
    /// Creates an empty parser.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Feeds bytes from the HTTP response body and returns every completed SSE event.
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Vec<SseEvent> {
        self.buffer.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            let line = &line[..line.len() - 1];
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let text = String::from_utf8_lossy(line);
            if let Some(event) = self.feed_line(text.as_ref()) {
                out.push(event);
            }
        }
        out
    }

    /// Flushes any trailing buffered event at end of stream.
    pub(crate) fn flush(&mut self) -> Option<SseEvent> {
        if !self.buffer.is_empty() {
            let tail = std::mem::take(&mut self.buffer);
            let tail = tail.strip_suffix(b"\r").unwrap_or(&tail);
            let text = String::from_utf8_lossy(tail);
            if let Some(event) = self.feed_line(text.as_ref()) {
                return Some(event);
            }
        }
        self.take_pending()
    }

    fn feed_line(&mut self, line: &str) -> Option<SseEvent> {
        if line.is_empty() {
            return self.take_pending();
        }
        if line.starts_with(':') {
            return None;
        }
        if let Some(value) = line.strip_prefix("event:") {
            let value = value.strip_prefix(' ').unwrap_or(value);
            self.event = Some(value.to_owned());
            return None;
        }
        if let Some(value) = line.strip_prefix("data:") {
            let value = value.strip_prefix(' ').unwrap_or(value);
            if !self.data.is_empty() {
                self.data.push('\n');
            }
            self.data.push_str(value);
        }
        None
    }

    fn take_pending(&mut self) -> Option<SseEvent> {
        if self.data.is_empty() {
            self.event = None;
            return None;
        }
        Some(SseEvent {
            event: self.event.take(),
            data: std::mem::take(&mut self.data),
        })
    }
}

/// Maps HTTP failure status codes to retryability consistent across providers.
pub(crate) fn is_retryable_status(status: u16) -> bool {
    matches!(status, 429 | 500..=599)
}

/// Builds a concise user-facing error message for a non-2xx HTTP status.
pub(crate) fn status_error(provider: &str, status: u16) -> String {
    match status {
        401 | 403 => format!("the {provider} key was refused (HTTP {status}); check the key"),
        429 => format!("{provider} is rate limiting requests (HTTP 429)"),
        _ => format!("{provider} failed or refused the request (HTTP {status})"),
    }
}
