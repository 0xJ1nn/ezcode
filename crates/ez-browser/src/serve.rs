//! The conversation with whoever started the driver: MCP, one JSON message on each line.

use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

use crate::pipe::text;
use crate::tools::{Driver, Options, Said, list};

/// The versions of MCP whose messages for tools are the ones used here. The newest is offered to any other.
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];

/// Answers calls from `input` on `output` until `input` ends, then ends the browser.
pub async fn serve(
    options: Options,
    input: impl AsyncBufRead + Unpin + Send + 'static,
    mut output: impl AsyncWrite + Unpin,
) -> std::io::Result<()> {
    let (sender, mut messages) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut lines = input.lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let mut driver = Driver::new(options);
    let mut waiting = std::collections::VecDeque::new();
    let served = async {
        loop {
            let next = match waiting.pop_front() {
                Some(line) => Some(line),
                None => messages.recv().await,
            };
            let Some(line) = next else {
                return Ok(());
            };
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                let error = json!({ "code": -32700, "message": "this line is no JSON" });
                say(&mut output, &json!({ "jsonrpc": "2.0", "id": null, "error": error })).await?;
                continue;
            };
            // A message without an id wants no answer.
            let Some(id) = message.get("id").cloned() else {
                continue;
            };
            let answer = if message["method"] == "tools/call" {
                let call = call(&mut driver, &message["params"]);
                tokio::pin!(call);
                loop {
                    tokio::select! {
                        done = &mut call => break Some(Ok(done)),
                        line = messages.recv() => match line {
                            Some(line) => match cancelled(&line) {
                                Some(call) if call == id => break None,
                                Some(call) => waiting.retain(|line| !is_call(line, &call)),
                                None => waiting.push_back(line),
                            },
                            // Nobody is left to answer.
                            None => return Ok(()),
                        },
                    }
                }
            } else {
                Some(answer(&message))
            };
            match answer {
                Some(Ok(result)) => say(&mut output, &json!({ "jsonrpc": "2.0", "id": id, "result": result })).await?,
                Some(Err(error)) => say(&mut output, &json!({ "jsonrpc": "2.0", "id": id, "error": error })).await?,
                None => {}
            }
        }
    }
    .await;
    driver.end().await;
    served
}

/// The result of a call to a tool. What went wrong is a result too, because the model should read it.
async fn call(driver: &mut Driver, params: &Value) -> Value {
    let input = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let done = driver.call(&text(&params["name"]), input).await;
    let is_error = done.is_err();
    let content = match done {
        Ok(Said::Text(text)) | Err(text) => json!({ "type": "text", "text": text }),
        Ok(Said::Picture(data)) => json!({ "type": "image", "data": data, "mimeType": "image/png" }),
    };
    json!({ "content": [content], "isError": is_error })
}

fn answer(message: &Value) -> Result<Value, Value> {
    match message["method"].as_str() {
        Some("initialize") => {
            let wanted = message["params"]["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS
                .iter()
                .find(|version| **version == wanted)
                .unwrap_or(&VERSIONS[0]);
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "ez-browser", "version": env!("CARGO_PKG_VERSION") },
            }))
        }
        Some("ping") => Ok(json!({})),
        Some("tools/list") => Ok(json!({ "tools": list() })),
        _ => Err(json!({ "code": -32601, "message": "there is no such method" })),
    }
}

/// The call that this line takes back, if it does.
fn cancelled(line: &str) -> Option<Value> {
    let message = serde_json::from_str::<Value>(line).ok()?;
    (message["method"] == "notifications/cancelled").then(|| message["params"]["requestId"].clone())
}

fn is_call(line: &str, id: &Value) -> bool {
    serde_json::from_str::<Value>(line).is_ok_and(|message| message.get("id") == Some(id))
}

async fn say(output: &mut (impl AsyncWrite + Unpin), message: &Value) -> std::io::Result<()> {
    output.write_all(format!("{message}\n").as_bytes()).await?;
    output.flush().await
}
