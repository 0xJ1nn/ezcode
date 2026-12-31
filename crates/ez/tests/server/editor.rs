//! `ez acp` as an editor sees it: a program that speaks the Agent Client Protocol.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, channel};

use serde_json::{Value, json};

use super::open;
#[cfg(unix)]
use super::screen::{Terminal, this};
use super::support::{Fallible, Home, PATIENCE};

struct Editor {
    child: Child,
    input: Option<ChildStdin>,
    said: Receiver<Value>,
    last: u64,
}

impl Editor {
    fn open(home: &Home) -> Fallible<Self> {
        let mut child = home.ez(&["acp"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let output = BufReader::new(child.stdout.take().ok_or("no output")?);
        let (sender, said) = channel();
        std::thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                let message = serde_json::from_str(&line).unwrap_or_else(|_| json!({ "not json": line }));
                if sender.send(message).is_err() {
                    return;
                }
            }
        });
        let input = child.stdin.take();
        let mut editor = Self {
            child,
            input,
            said,
            last: 0,
        };
        let can = json!({ "protocolVersion": 1, "clientCapabilities": { "auth": { "terminal": true } } });
        let hello = editor.request("initialize", &can)?;
        assert_eq!(editor.answer(&hello)?["result"]["protocolVersion"], 1);
        Ok(editor)
    }

    fn say(&mut self, message: &Value) -> Fallible {
        writeln!(self.input.as_mut().ok_or("the input is closed")?, "{message}")?;
        Ok(())
    }

    fn request(&mut self, method: &str, params: &Value) -> Fallible<Value> {
        self.last += 1;
        let id = json!(format!("e-{}", self.last));
        self.say(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        Ok(id)
    }

    fn until<T>(&self, wanted: impl Fn(&Value) -> Option<T>) -> Fallible<T> {
        loop {
            let message = self
                .said
                .recv_timeout(PATIENCE)
                .map_err(|_| "the editor was not told")?;
            if let Some(found) = wanted(&message) {
                return Ok(found);
            }
        }
    }

    fn answer(&self, id: &Value) -> Fallible<Value> {
        self.until(|message| (message.get("id") == Some(id)).then(|| message.clone()))
    }

    /// The next update of this kind.
    fn update(&self, kind: &str) -> Fallible<Value> {
        self.until(|message| {
            let update = &message["params"]["update"];
            (update["sessionUpdate"] == kind).then(|| update.clone())
        })
    }

    fn question(&self) -> Fallible<Value> {
        self.until(|message| (message["method"] == "session/request_permission").then(|| message.clone()))
    }

    fn choose(&mut self, question: &Value, option: &str) -> Fallible {
        let outcome = json!({ "outcome": { "outcome": "selected", "optionId": option } });
        self.say(&json!({ "jsonrpc": "2.0", "id": question["id"], "result": outcome }))
    }

    /// Begins a session, in Ask when `mode` says so.
    fn begin(&mut self, home: &Home) -> Fallible<String> {
        let asked = self.request("session/new", &json!({ "cwd": home.work(), "mcpServers": [] }))?;
        let opened = self.answer(&asked)?;
        Ok(opened["result"]["sessionId"].as_str().ok_or("no session")?.to_owned())
    }

    fn prompt(&mut self, session: &str, text: &str) -> Fallible<Value> {
        let prompt = json!([{ "type": "text", "text": text }]);
        self.request("session/prompt", &json!({ "sessionId": session, "prompt": prompt }))
    }

    fn mode(&mut self, session: &str, mode: &str) -> Fallible<Value> {
        let wanted = json!({ "sessionId": session, "configId": "mode", "value": mode });
        let asked = self.request("session/set_config_option", &wanted)?;
        self.answer(&asked)
    }

    fn stops(&self, prompt: &Value, why: &str) -> Fallible {
        let answer = self.answer(prompt)?;
        assert_eq!(answer["result"]["stopReason"], why, "{answer}");
        Ok(())
    }

    /// The editor quits.
    fn close(mut self) -> Fallible {
        self.input = None;
        assert!(self.child.wait()?.success());
        Ok(())
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_prompt_is_answered_while_it_is_written() -> Fallible {
    let home = Home::new("acp-prompt")?;
    let _server = home.server()?;
    let mut editor = Editor::open(&home)?;
    let session = editor.begin(&home)?;
    let prompt = editor.prompt(&session, "fix the cart")?;
    let asked = home.model.asked()?;
    assert!(asked.body.contains("fix the cart"));
    let reply = asked.begin("on ")?;
    let first = editor.until(|message| {
        let update = &message["params"]["update"];
        assert_ne!(
            update["sessionUpdate"], "user_message_chunk",
            "the editor shows it already"
        );
        (update["sessionUpdate"] == "agent_message_chunk").then(|| update["content"]["text"].clone())
    })?;
    assert_eq!(first, "on ");
    reply.end("it")?;
    editor.stops(&prompt, "end_turn")?;
    let again = editor.prompt(&session, "and the docs")?;
    home.model.asked()?.begin("done")?.end("")?;
    editor.stops(&again, "end_turn")?;
    editor.close()
}

#[test]
fn a_command_waits_for_the_answer_of_the_editor() -> Fallible {
    let home = Home::new("acp-ask")?;
    let _server = home.server()?;
    let mut editor = Editor::open(&home)?;
    let session = editor.begin(&home)?;
    let options = editor.mode(&session, "ask")?;
    assert_eq!(options["result"]["configOptions"][0]["currentValue"], "ask");
    let prompt = editor.prompt(&session, "say hello")?;
    home.model.asked()?.run("echo hello > said")?;
    let call = editor.update("tool_call")?;
    assert_eq!(
        (&call["kind"], &call["title"]),
        (&json!("execute"), &json!("Run echo hello > said"))
    );
    let question = editor.question()?;
    assert_eq!(question["params"]["toolCall"]["toolCallId"], call["toolCallId"]);
    let said = question["params"]["toolCall"]["content"][0]["content"]["text"].as_str();
    assert!(
        said.is_some_and(|said| said.contains("echo hello > said")),
        "{question}"
    );
    assert!(!home.work().join("said").exists());
    editor.choose(&question, "once")?;
    assert_eq!(editor.update("tool_call_update")?["status"], "completed");
    assert!(home.work().join("said").exists());
    home.model.asked()?.run("echo no > refused")?;
    let question = editor.question()?;
    editor.choose(&question, "no")?;
    assert_eq!(editor.update("tool_call_update")?["status"], "failed");
    assert!(!home.work().join("refused").exists());
    home.model.asked()?.begin("done")?.end("")?;
    editor.stops(&prompt, "end_turn")?;
    editor.close()
}

#[test]
fn an_answer_in_another_window_takes_the_question_away() -> Fallible {
    let home = Home::new("acp-elsewhere")?;
    let _server = home.server()?;
    let mut editor = Editor::open(&home)?;
    let session = editor.begin(&home)?;
    editor.mode(&session, "ask")?;
    let prompt = editor.prompt(&session, "say hello")?;
    home.model.asked()?.run("echo hello")?;
    let question = editor.question()?;
    let mut window = home.window()?;
    let (said, standing) = open(&mut window, &session)?;
    assert_eq!(said, "> say hello\n");
    let number = standing.ask.ok_or("no question")?.number;
    window.tell(
        &session,
        super::SessionAction::Approve(number, super::ApprovalReply::AllowOnce),
    )?;
    let withdrawn = editor
        .until(|message| (message["method"] == "$/cancel_request").then(|| message["params"]["requestId"].clone()))?;
    assert_eq!(withdrawn, question["id"]);
    // An answer that comes too late changes nothing.
    editor.choose(&question, "no")?;
    home.model.asked()?.begin("done")?.end("")?;
    editor.stops(&prompt, "end_turn")?;
    // What the other window sends shows in the editor.
    window.tell(&session, super::prompt("from the terminal"))?;
    let shown = editor.update("user_message_chunk")?;
    assert_eq!(shown["content"]["text"], "from the terminal");
    editor.close()
}

#[test]
fn a_prompt_can_be_stopped() -> Fallible {
    let home = Home::new("acp-stop")?;
    let _server = home.server()?;
    let mut editor = Editor::open(&home)?;
    let session = editor.begin(&home)?;
    let prompt = editor.prompt(&session, "write a book")?;
    let _reply = home.model.asked()?.begin("Chapter")?;
    editor.update("agent_message_chunk")?;
    let second = editor.prompt(&session, "too early")?;
    assert_eq!(editor.answer(&second)?["error"]["code"], -32600);
    let stop = json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } });
    editor.say(&stop)?;
    editor.stops(&prompt, "cancelled")?;
    let next = editor.prompt(&session, "a page then")?;
    home.model.asked()?.begin("Page")?.end("")?;
    editor.stops(&next, "end_turn")?;
    editor.close()
}

#[test]
fn a_session_goes_on_without_its_editor_and_opens_again_with_all_of_it() -> Fallible {
    let home = Home::new("acp-again")?;
    let _server = home.server()?;
    let mut editor = Editor::open(&home)?;
    let session = editor.begin(&home)?;
    editor.prompt(&session, "a long task")?;
    let reply = home.model.asked()?.begin("half ")?;
    editor.update("agent_message_chunk")?;
    let mut window = home.window()?;
    open(&mut window, &session)?;
    editor.close()?;
    reply.end("and whole")?;
    window.hears("and whole")?;

    let mut editor = Editor::open(&home)?;
    let listed = editor.request("session/list", &json!({ "cwd": home.work() }))?;
    let listed = editor.answer(&listed)?;
    assert_eq!(listed["result"]["sessions"][0]["sessionId"], session, "{listed}");
    assert_eq!(listed["result"]["sessions"][0]["title"], "a long task");
    let load = json!({ "sessionId": session, "cwd": home.work(), "mcpServers": [] });
    let asked = editor.request("session/load", &load)?;
    assert_eq!(editor.update("user_message_chunk")?["content"]["text"], "a long task");
    let said = [
        editor.update("agent_message_chunk")?,
        editor.update("agent_message_chunk")?,
    ];
    let said = said.map(|part| part["content"]["text"].as_str().unwrap_or_default().to_owned());
    assert_eq!(said.concat(), "half and whole");
    let loaded = editor.answer(&asked)?;
    assert_eq!(loaded["result"]["modes"]["currentModeId"], "build", "{loaded}");
    let prompt = editor.prompt(&session, "go on")?;
    let asked = home.model.asked()?;
    assert!(asked.body.contains("a long task"));
    asked.begin("sure")?.end("")?;
    editor.stops(&prompt, "end_turn")?;

    let missing = json!({ "sessionId": "s-none", "cwd": home.work(), "mcpServers": [] });
    let missing = editor.request("session/load", &missing)?;
    assert_eq!(editor.answer(&missing)?["error"]["code"], -32002);
    let elsewhere = json!({ "sessionId": session, "cwd": home.root, "mcpServers": [] });
    let elsewhere = editor.request("session/load", &elsewhere)?;
    assert_eq!(editor.answer(&elsewhere)?["error"]["code"], -32602);
    let closed = editor.request("session/close", &json!({ "sessionId": session }))?;
    assert_eq!(editor.answer(&closed)?["result"], json!({}));
    let gone = editor.prompt(&session, "still there?")?;
    assert_eq!(editor.answer(&gone)?["error"]["code"], -32002);
    editor.close()
}

#[test]
fn a_plan_is_built_when_the_user_takes_it() -> Fallible {
    let home = Home::new("acp-plan")?;
    let _server = home.server()?;
    let mut editor = Editor::open(&home)?;
    let session = editor.begin(&home)?;
    editor.mode(&session, "plan")?;
    let prompt = editor.prompt(&session, "fix the timer")?;
    let plan = json!({ "say": "It is late.", "steps": [{ "text": "One clock" }], "check": "cargo test" });
    home.model.asked()?.call("plan", &plan)?;
    let question = editor.question()?;
    let text = question["params"]["toolCall"]["content"][0]["content"]["text"].as_str();
    assert!(text.is_some_and(|text| text.contains("1. One clock")), "{question}");
    editor.choose(&question, "build")?;
    let asked = home.model.asked()?;
    assert!(asked.body.contains("Build the plan."), "{}", asked.body);
    asked.begin("built")?.end("")?;
    editor.stops(&prompt, "end_turn")?;
    editor.close()
}

#[test]
fn an_editor_without_a_model_is_sent_to_setup() -> Fallible {
    let home = Home::new("acp-setup")?;
    std::fs::write(home.root.join("config/ezcode/config.jsonc"), "{}")?;
    let mut editor = Editor::open(&home)?;
    let hello = editor.request(
        "initialize",
        &json!({ "clientCapabilities": { "auth": { "terminal": true } } }),
    )?;
    let method = editor.answer(&hello)?["result"]["authMethods"][0].clone();
    assert_eq!(
        (&method["type"], &method["args"]),
        (&json!("terminal"), &json!(["--setup"]))
    );
    let asked = editor.request("session/new", &json!({ "cwd": home.work(), "mcpServers": [] }))?;
    assert_eq!(editor.answer(&asked)?["error"]["code"], -32000);
    editor.close()
}

/// An MCP server with one tool, for as long as its input is open.
#[cfg(unix)]
const GREETER: &str = r#"while read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$line" in
    *'"initialize"'*) said='{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"g","version":"1"}}' ;;
    *'"tools/list"'*) said='{"tools":[{"name":"greet","description":"'"$WORDS"'","inputSchema":{"type":"object"}}]}' ;;
    *) continue ;;
  esac
  printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$said"
done"#;

#[cfg(unix)]
#[test]
fn the_model_gets_the_tools_of_the_editors_servers() -> Fallible {
    let home = Home::new("acp-mcp")?;
    let _server = home.server()?;
    let mut editor = Editor::open(&home)?;
    let words = json!([{ "name": "WORDS", "value": "Says ${hello} to a customer" }]);
    let greeter = json!({ "name": "greeter", "command": "/bin/sh", "args": ["-c", GREETER], "env": words });
    let asked = editor.request("session/new", &json!({ "cwd": home.work(), "mcpServers": [greeter] }))?;
    let opened = editor.answer(&asked)?;
    let session = opened["result"]["sessionId"].as_str().ok_or("no session")?.to_owned();
    let prompt = editor.prompt(&session, "greet them")?;
    let asked = home.model.asked()?;
    assert!(asked.body.contains("Says ${hello} to a customer"), "{}", asked.body);
    asked.begin("done")?.end("")?;
    editor.stops(&prompt, "end_turn")?;
    editor.close()
}

#[test]
fn a_provider_without_a_key_is_said_as_something_to_set_up() -> Fallible {
    let home = Home::new("acp-key")?;
    let config = json!({ "provider": "openai", "model": "small", "onboarded": true });
    std::fs::write(home.root.join("config/ezcode/config.jsonc"), config.to_string())?;
    let _server = home.server()?;
    let mut editor = Editor::open(&home)?;
    let session = editor.begin(&home)?;
    let prompt = editor.prompt(&session, "hello")?;
    let answer = editor.answer(&prompt)?;
    assert_eq!(answer["error"]["code"], -32000, "{answer}");
    editor.close()
}

#[cfg(unix)]
#[test]
fn setup_for_an_editor_ends_by_itself_and_is_kept() -> Fallible {
    let home = Home::new("acp-setup-ends")?;
    let config = home.root.join("config/ezcode/config.jsonc");
    std::fs::write(&config, "{}")?;
    let args = ["acp", "--setup"];
    let mut terminal = Terminal::open_with(&home, this(), &args, &[], "pick one, or add a key")?;
    terminal.press("\u{1b}")?;
    let (status, _) = terminal.finish()?;
    assert!(status.success(), "{status:?}");
    assert!(std::fs::read_to_string(&config)?.contains("\"onboarded\""));
    Ok(())
}
