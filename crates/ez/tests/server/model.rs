//! A model that answers when the test says so.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};

use serde_json::{Value, json};

use super::{Fallible, PATIENCE};

/// A server that speaks the chat format. Each request waits until the test answers it.
pub struct Model {
    pub address: String,
    asked: Receiver<Asked>,
}

pub struct Asked {
    pub body: String,
    stream: TcpStream,
}

impl Model {
    pub fn new() -> Fallible<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}/v1", listener.local_addr()?);
        let (sender, asked) = channel();
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if let Ok(Some(request)) = Asked::read(stream)
                    && sender.send(request).is_err()
                {
                    return;
                }
            }
        });
        Ok(Self { address, asked })
    }

    /// The next request, once it has come.
    pub fn asked(&self) -> Fallible<Asked> {
        self.asked
            .recv_timeout(PATIENCE)
            .map_err(|_| "the model was not asked".into())
    }

    /// Whether no request came that the test has not seen.
    pub fn asked_nothing(&self) -> bool {
        self.asked.try_recv().is_err()
    }
}

impl Asked {
    fn read(mut stream: TcpStream) -> Fallible<Option<Self>> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut request_line = String::new();
        if reader.read_line(&mut request_line)? == 0 {
            // Closed before it asked anything, as when the server ends while it looks for models.
            return Ok(None);
        }
        let (mut length, mut has_key) = (0, false);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line)?;
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse()?;
            }
            has_key |= line.to_ascii_lowercase().starts_with("authorization: bearer a-key");
            if line.trim().is_empty() {
                break;
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        if request_line.starts_with("GET ") && request_line.contains("/models") {
            let (status, body) = if has_key {
                ("200 OK", r#"{"data":[{"id":"behind-a-key"}]}"#)
            } else {
                ("401 Unauthorized", "{}")
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(format!("{head}{body}").as_bytes())?;
            return Ok(None);
        }
        let body = String::from_utf8(body)?;
        Ok(Some(Self { body, stream }))
    }

    /// Begins to answer.
    pub fn begin(mut self, text: &str) -> Fallible<Self> {
        self.stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n")?;
        self.more(text)?;
        Ok(self)
    }

    fn more(&mut self, text: &str) -> Fallible {
        self.delta(&json!({ "content": text }), None)
    }

    fn delta(&mut self, delta: &Value, finish: Option<&str>) -> Fallible {
        let chunk = json!({ "choices": [{ "delta": delta, "finish_reason": finish }] });
        write!(self.stream, "data: {chunk}\n\n")?;
        Ok(())
    }

    /// Says the rest and ends the reply.
    pub fn end(mut self, text: &str) -> Fallible {
        self.more(text)?;
        self.delta(&json!({}), Some("stop"))?;
        write!(self.stream, "data: [DONE]\n\n")?;
        Ok(())
    }

    /// Asks for a command and ends the reply.
    pub fn run(self, command: &str) -> Fallible {
        self.call("shell", &json!({ "command": command }))
    }

    /// Asks for a tool and ends the reply.
    pub fn call(self, tool: &str, input: &Value) -> Fallible {
        let mut reply = self.begin("")?;
        let call = json!({ "index": 0, "id": "c-1", "function": { "name": tool, "arguments": input.to_string() } });
        reply.delta(&json!({ "tool_calls": [call] }), None)?;
        reply.delta(&json!({}), Some("tool_calls"))?;
        write!(reply.stream, "data: [DONE]\n\n")?;
        Ok(())
    }
}
