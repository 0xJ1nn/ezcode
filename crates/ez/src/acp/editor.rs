//! The way to the editor: what it is told, and what it is asked.

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Mutex, PoisonError};

use serde_json::{Value, json};

use super::rpc::{Refusal, answer};

/// What the editor was asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Matter {
    /// Whether a call may run: the question with this number.
    Call(u64),
    /// Whether to do the plan with this id.
    Plan(String),
}

/// The editor at the other end.
pub(super) struct Editor {
    out: Mutex<Box<dyn Write + Send>>,
    asked: Mutex<Asked>,
}

/// The questions it has not answered yet, by the id of the request, with the session each is for.
#[derive(Default)]
struct Asked {
    last: u64,
    open: HashMap<u64, (String, Matter)>,
}

impl Editor {
    pub(super) fn new(out: impl Write + Send + 'static) -> Self {
        Self {
            out: Mutex::new(Box::new(out)),
            asked: Mutex::default(),
        }
    }

    fn tell(&self, message: &Value) {
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        // An editor that is gone hears nothing. Its input ends too, and that ends the program.
        let _ = writeln!(out, "{message}").and_then(|()| out.flush());
    }

    /// Answers a request.
    pub(super) fn answer(&self, id: &Value, result: Result<Value, Refusal>) {
        self.tell(&answer(id, result));
    }

    /// Tells what happened in a session.
    pub(super) fn update(&self, session: &str, update: &Value) {
        let params = json!({ "sessionId": session, "update": update });
        self.tell(&json!({ "jsonrpc": "2.0", "method": "session/update", "params": params }));
    }

    /// Asks the user, and returns the id the answer will have.
    pub(super) fn ask(&self, session: &str, matter: Matter, call: &Value, options: &Value) -> u64 {
        let id = {
            let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
            asked.last += 1;
            let id = asked.last;
            asked.open.insert(id, (session.to_owned(), matter));
            id
        };
        let params = json!({ "sessionId": session, "toolCall": call, "options": options });
        self.tell(&json!({ "jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": params }));
        id
    }

    /// The session and the matter an answer is about, once.
    pub(super) fn answered(&self, id: &Value) -> Option<(String, Matter)> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.open.remove(&id.as_u64()?)
    }

    /// Takes a question back that needs no answer any more.
    pub(super) fn take_back(&self, id: u64) {
        if self.answered(&json!(id)).is_some() {
            let params = json!({ "requestId": id });
            self.tell(&json!({ "jsonrpc": "2.0", "method": "$/cancel_request", "params": params }));
        }
    }
}
