//! JSON-RPC 2.0, one message a line.

use serde_json::{Value, json};

/// Why a request is refused.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Refusal {
    code: i32,
    message: String,
    data: Option<Value>,
}

impl Refusal {
    fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    /// A message this program does not understand, or one that came too early.
    pub(super) fn invalid_request(message: impl Into<String>) -> Self {
        Self::new(-32600, message)
    }

    /// A method there is none of.
    pub(super) fn no_method(method: &str) -> Self {
        Self::new(-32601, format!("there is no method `{method}`"))
    }

    /// Something in the parameters that cannot be used.
    pub(super) fn invalid(message: impl Into<String>) -> Self {
        Self::new(-32602, message)
    }

    /// Something that went wrong here.
    pub(super) fn failed(message: impl Into<String>) -> Self {
        Self::new(-32603, message)
    }

    /// The user has to set something up first.
    pub(super) fn needs_setup(message: impl Into<String>) -> Self {
        Self::new(-32000, message)
    }

    /// A session that is not there, or not open in this editor.
    pub(super) fn no_session(id: &str, message: impl Into<String>) -> Self {
        Self {
            data: Some(json!({ "sessionId": id })),
            ..Self::new(-32002, message)
        }
    }
}

/// A line of the editor.
#[derive(Debug, PartialEq)]
pub(super) enum Line {
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    Notice {
        method: String,
        params: Value,
    },
    /// The answer to a request of ours. `None` when the editor could not answer it.
    Answer {
        id: Value,
        result: Option<Value>,
    },
}

/// Reads a line. A refusal comes with the id of the request it is for, when that could be read.
pub(super) fn read(text: &str) -> Result<Line, (Value, Refusal)> {
    let not_json = |error: serde_json::Error| (Value::Null, Refusal::new(-32700, format!("not JSON: {error}")));
    let mut message: Value = serde_json::from_str(text).map_err(not_json)?;
    let id = message.get("id").cloned();
    let refuse = |why: &str| (id.clone().unwrap_or(Value::Null), Refusal::invalid_request(why));
    if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(refuse("this is not a JSON-RPC 2.0 message"));
    }
    if message.get("method").is_none() {
        let is_answer = message.get("result").is_some() || message.get("error").is_some();
        return match &id {
            Some(id) if is_answer => Ok(Line::Answer {
                id: id.clone(),
                result: message.get_mut("result").map(Value::take),
            }),
            Some(_) | None => Err(refuse("the message names no method")),
        };
    }
    let Some(method) = message.get("method").and_then(Value::as_str).map(str::to_owned) else {
        return Err(refuse("the method is not text"));
    };
    let params = message.get_mut("params").map(Value::take).unwrap_or_default();
    Ok(match id {
        Some(id) => Line::Request { id, method, params },
        None => Line::Notice { method, params },
    })
}

/// The answer to a request.
pub(super) fn answer(id: &Value, result: Result<Value, Refusal>) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(refusal) => {
            let mut error = json!({ "code": refusal.code, "message": refusal.message });
            if let Some(data) = refusal.data {
                error["data"] = data;
            }
            json!({ "jsonrpc": "2.0", "id": id, "error": error })
        }
    }
}

/// Text the parameters must have.
pub(super) fn text<'a>(params: &'a Value, name: &str) -> Result<&'a str, Refusal> {
    let text = params.get(name).and_then(Value::as_str);
    text.ok_or_else(|| Refusal::invalid(format!("`{name}` must be text")))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Line, Refusal, answer, read};

    #[test]
    fn tells_requests_notices_and_answers_apart() {
        let request = read(r#"{"jsonrpc":"2.0","id":1,"method":"a","params":{"b":2}}"#);
        let (method, params) = ("a".to_owned(), json!({ "b": 2 }));
        assert_eq!(
            request,
            Ok(Line::Request {
                id: json!(1),
                method: method.clone(),
                params
            })
        );
        let params = Value::Null;
        assert_eq!(
            read(r#"{"jsonrpc":"2.0","method":"a"}"#),
            Ok(Line::Notice { method, params })
        );
        let answered = |result| Ok(Line::Answer { id: json!("x"), result });
        assert_eq!(
            read(r#"{"jsonrpc":"2.0","id":"x","result":3}"#),
            answered(Some(json!(3)))
        );
        assert_eq!(read(r#"{"jsonrpc":"2.0","id":"x","error":{}}"#), answered(None));
    }

    #[test]
    fn a_line_that_cannot_be_read_is_refused_by_its_id() {
        let refused = |text: &str| read(text).err().map(|(id, refusal)| answer(&id, Err(refusal)));
        let code = |text: &str| refused(text).map(|said| (said["id"].clone(), said["error"]["code"].clone()));
        assert_eq!(code("{"), Some((Value::Null, json!(-32700))));
        assert_eq!(code(r#"{"id":4,"method":"a"}"#), Some((json!(4), json!(-32600))));
        assert_eq!(code(r#"{"jsonrpc":"2.0","id":4}"#), Some((json!(4), json!(-32600))));
        assert_eq!(
            code(r#"{"jsonrpc":"2.0","id":4,"method":5}"#),
            Some((json!(4), json!(-32600)))
        );
        let gone = answer(&json!(1), Err(Refusal::no_session("s-1", "gone")));
        assert_eq!(gone["error"]["data"], json!({ "sessionId": "s-1" }));
    }
}
