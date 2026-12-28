//! The driver as an MCP client meets it, with the browser of this computer and pages served from it.
//!
//! Without Chrome or Chromium the tests end early and say so.

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ez_browser::{Files, Options, serve};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf, split};

type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct Client {
    to: WriteHalf<DuplexStream>,
    from: Lines<BufReader<ReadHalf<DuplexStream>>>,
    done: tokio::task::JoinHandle<std::io::Result<()>>,
    last: u64,
}

impl Client {
    fn new(time: Option<Duration>, program: Option<PathBuf>) -> Self {
        let options = Options {
            program,
            time,
            files: Files::Closed,
        };
        let ((mine, its), (its_out, my_in)) = (tokio::io::duplex(1 << 20), tokio::io::duplex(1 << 20));
        let (_, to) = split(mine);
        let (input, _) = split(its);
        let (_, output) = split(its_out);
        let (from, _) = split(my_in);
        Self {
            to,
            from: BufReader::new(from).lines(),
            done: tokio::spawn(serve(options, BufReader::new(input), output)),
            last: 0,
        }
    }

    async fn send(&mut self, message: &Value) -> Outcome {
        Ok(self.to.write_all(format!("{message}\n").as_bytes()).await?)
    }

    async fn ask(&mut self, method: &str, params: Value) -> Outcome<Value> {
        self.last += 1;
        let message = json!({ "jsonrpc": "2.0", "id": self.last, "method": method, "params": params });
        self.send(&message).await?;
        let answer: Value = serde_json::from_str(&self.from.next_line().await?.ok_or("the driver ended")?)?;
        assert_eq!(answer["id"], self.last, "{answer}");
        Ok(answer)
    }

    /// The text of an answer, or what went wrong.
    async fn call(&mut self, tool: &str, input: Value) -> Outcome<Result<String, String>> {
        let answer = self
            .ask("tools/call", json!({ "name": tool, "arguments": input }))
            .await?;
        let result = &answer["result"];
        let content = &result["content"][0];
        let said = content["text"]
            .as_str()
            .or(content["data"].as_str())
            .ok_or("no content")?
            .to_owned();
        Ok(if result["isError"] == true { Err(said) } else { Ok(said) })
    }

    async fn end(self) -> Outcome {
        drop(self.to);
        Ok(self.done.await??)
    }
}

/// Serves pages until the test ends, by their path.
fn site(pages: &'static [(&'static str, &'static str)]) -> Outcome<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut request = [0_u8; 4096];
                let read = stream.read(&mut request).unwrap_or_default();
                let request = String::from_utf8_lossy(&request[..read]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default();
                let page = pages.iter().find(|(at, _)| *at == path);
                let (status, body) = page.map_or(("404 Not Found", ""), |(_, body)| ("200 OK", *body));
                let kind = if path.ends_with(".zip") {
                    "application/zip"
                } else {
                    "text/html"
                };
                let body = body.replace("PORT", &port.to_string());
                let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nConnection: close");
                let _ = write!(stream, "{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
            });
        }
    });
    Ok(port)
}

/// The number in front of the thing with this role and name.
fn number(page: &str, thing: &str) -> Outcome<u64> {
    let line = page.lines().find(|line| line.contains(&format!("] {thing}")));
    let line = line.ok_or_else(|| format!("no {thing} in:\n{page}"))?;
    Ok(line
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or_default()
        .parse()?)
}

/// On Windows the driver needs `ez` around the browser, so the test in `crates/ez/tests/browser.rs` covers it there.
fn has_browser() -> bool {
    let apps = [
        "Google Chrome.app/Contents/MacOS/Google Chrome",
        "Chromium.app/Contents/MacOS/Chromium",
    ];
    let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found = apps.iter().any(|app| Path::new("/Applications").join(app).is_file())
        || std::env::split_paths(&path).any(|folder| names.iter().any(|name| folder.join(name).is_file()));
    if !found {
        eprintln!("skipped: no Chrome or Chromium on this computer");
    }
    found
}

const FORM: &str = r#"<!DOCTYPE html><title>Form</title><h1>Sign up</h1>
<label>Name <input id="name" value="Old"></label>
<label>Password <input id="secret" type="password" value="correct-horse"></label>
<label>City <select id="city"><option>Berlin</option><option>New York</option><option>New Delhi</option></select></label>
<label><input type="checkbox" checked> News</label>
<button id="go">Send</button><button id="show">Show password</button><button id="drop">Delete</button>
<a href="/next">Next</a><a href="/next" target="_blank">New tab</a><a href="/file.zip">File</a>
<p id="said">Nothing yet</p>
<script>
const said = document.getElementById('said'), secret = document.getElementById('secret');
go.onclick = e => { said.textContent = `Hello ${document.getElementById('name').value} from ${city.value}, by hand: ${e.isTrusted}`; };
show.onclick = () => { secret.type = 'text'; said.textContent = 'It is ' + secret.value; };
drop.onclick = () => { said.textContent = confirm('Delete all?') ? 'Deleted' : 'Kept'; };
city.onchange = () => { said.textContent = 'Now ' + city.value; };
document.onkeydown = e => { if (e.key === 'Escape') said.textContent = 'Escaped'; };
</script>"#;
const PAGES: &[(&str, &str)] = &[
    ("/", FORM),
    ("/next", "<!DOCTYPE html><title>Next page</title><h1>You are here</h1>"),
    (
        "/endless",
        "<!DOCTYPE html><title>Endless</title><script>for (;;) {}</script>",
    ),
    ("/file.zip", "PK"),
    (
        "/frames",
        "<!DOCTYPE html><title>Frames</title><h1>Around</h1><div style='height:300px'></div>\
         <iframe src='/inner'></iframe><iframe src='http://localhost:PORT/inner'></iframe>",
    ),
    (
        "/inner",
        "<!DOCTYPE html><p id=p>Quiet</p><button onclick=\"p.textContent = 'Pressed at ' + location.hostname\">Press me</button>",
    ),
];

#[tokio::test]
async fn a_form_is_read_filled_and_sent() -> Outcome {
    if !has_browser() {
        return Ok(());
    }
    let port = site(PAGES)?;
    let mut client = Client::new(Some(Duration::from_secs(20)), None);
    let page = client
        .call("open", json!({ "url": format!("http://127.0.0.1:{port}/") }))
        .await??;
    assert!(page.starts_with(&format!("Form\nhttp://127.0.0.1:{port}/\n")), "{page}");
    assert!(
        page.contains("heading \"Sign up\"") && page.contains("checkbox \"News\" (checked)"),
        "{page}"
    );
    assert!(
        page.contains("(password, not shown)") && !page.contains("correct-horse"),
        "{page}"
    );

    let page = client
        .call(
            "write",
            json!({ "node": number(&page, "textbox \"Name")?, "text": "Ada" }),
        )
        .await??;
    assert!(page.contains("= \"Ada\""), "{page}");
    let list = number(&page, "combobox \"City")?;
    let page = client
        .call("write", json!({ "node": list, "text": "New Delhi" }))
        .await??;
    assert!(page.contains("Now New Delhi"), "{page}");
    let wrong = client.call("write", json!({ "node": list, "text": "Paris" })).await?;
    assert!(wrong.is_err_and(|why| why.contains("no choice")));
    let page = client
        .call("click", json!({ "node": number(&page, "button \"Send\"")? }))
        .await??;
    assert!(page.contains("Hello Ada from New Delhi, by hand: true"), "{page}");

    let page = client
        .call("click", json!({ "node": number(&page, "button \"Show password\"")? }))
        .await??;
    assert!(
        page.contains("It is (password, not shown)") && !page.contains("correct-horse"),
        "{page}"
    );
    let picture = client.call("picture", json!({})).await??;
    assert!(picture.starts_with("iVBORw0KGgo"), "a PNG in base64");

    let delete = number(&page, "button \"Delete\"")?;
    let kept = client.call("click", json!({ "node": delete })).await??;
    assert!(
        kept.contains("\"Delete all?\". The answer was no.") && kept.contains("\"Kept\""),
        "{kept}"
    );
    let deleted = client.call("click", json!({ "node": delete, "yes": true })).await??;
    assert!(
        deleted.contains("The answer was yes.") && deleted.contains("\"Deleted\""),
        "{deleted}"
    );
    let page = client.call("press", json!({ "key": "Escape" })).await??;
    assert!(page.contains("Escaped"), "{page}");
    client.end().await
}

#[tokio::test]
async fn links_tabs_files_and_frames_work() -> Outcome {
    if !has_browser() {
        return Ok(());
    }
    let port = site(PAGES)?;
    let at = |path: &str| json!({ "url": format!("http://127.0.0.1:{port}{path}") });
    let mut client = Client::new(Some(Duration::from_secs(20)), None);
    let first = client.call("open", at("/")).await??;
    let old = number(&first, "link \"Next\"")?;
    let file = client
        .call("click", json!({ "node": number(&first, "link \"File\"")? }))
        .await??;
    assert!(
        file.contains("offered the file \"file.zip\". It was not saved."),
        "{file}"
    );
    let opened = client
        .call("click", json!({ "node": number(&first, "link \"New tab\"")? }))
        .await??;
    assert!(
        opened.contains("opened tab 2") && opened.contains("Sign up"),
        "{opened}"
    );
    let second = client.call("tab", json!({ "number": 2 })).await??;
    assert!(
        second.contains("You are here") && second.contains("Tab 2 of the open tabs 1, 2"),
        "{second}"
    );
    client.call("tab", json!({ "number": 1 })).await??;

    let framed = client.call("open", at("/frames")).await??;
    let stale = client.call("click", json!({ "node": old })).await?;
    assert!(stale.is_err_and(|why| why.contains("read it again")));
    let buttons: Vec<u64> = framed
        .lines()
        .filter(|line| line.contains("button \"Press me\""))
        .filter_map(|line| line.trim_start_matches('[').split(']').next()?.parse().ok())
        .collect();
    assert_eq!(buttons.len(), 2, "{framed}");
    for button in &buttons {
        client.call("click", json!({ "node": button })).await??;
    }
    let pressed = client.call("read", json!({})).await??;
    assert!(
        pressed.contains("Pressed at 127.0.0.1") && pressed.contains("Pressed at localhost"),
        "{pressed}"
    );
    client.end().await
}

#[tokio::test]
async fn a_page_that_hangs_costs_one_answer() -> Outcome {
    if !has_browser() {
        return Ok(());
    }
    let port = site(PAGES)?;
    let at = |path: &str| json!({ "url": format!("http://127.0.0.1:{port}{path}") });
    let mut client = Client::new(Some(Duration::from_secs(5)), None);
    // On a busy computer the browser itself can need longer than that to start, which is another answer.
    while let Err(why) = client.call("open", at("/next")).await? {
        assert!(why.contains("after its start"), "{why}");
    }
    let hung = client.call("open", at("/endless")).await?;
    let late = |why: &String| why.contains("no sign of life for 5 seconds");
    assert!(hung.as_ref().is_err_and(late), "{hung:?}");
    assert!(client.call("open", at("/next")).await??.contains("You are here"));

    // The user stops a call: nothing answers it, and the next one is answered.
    let stopped = json!({ "jsonrpc": "2.0", "id": "x", "method": "tools/call",
        "params": { "name": "open", "arguments": at("/endless") } });
    client.send(&stopped).await?;
    // One that still waits for its turn is taken back too.
    let next = json!({ "jsonrpc": "2.0", "id": "y", "method": "tools/call",
        "params": { "name": "open", "arguments": at("/") } });
    client.send(&next).await?;
    for id in ["y", "x"] {
        let about = json!({ "requestId": id });
        let cancel = json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": about });
        client.send(&cancel).await?;
    }
    let ping = client.ask("ping", json!({})).await?;
    assert_eq!(ping["result"], json!({}));
    client.end().await
}

#[cfg(unix)]
#[tokio::test]
async fn a_browser_that_hangs_is_ended_with_its_profile() -> Outcome {
    let folder = std::env::temp_dir().join(format!("ez-hanging-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let program = folder.join("chrome");
    std::fs::write(&program, "#!/bin/sh\necho \"$$ $*\" > \"$0.said\"\nexec sleep 600\n")?;
    std::fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    let mut client = Client::new(Some(Duration::from_secs(1)), Some(program.clone()));
    let said = client.call("open", json!({ "url": "https://a.example" })).await?;
    assert!(
        said.as_ref()
            .is_err_and(|why| why.contains("did not answer for 1 seconds after its start")),
        "{said:?}"
    );
    let started = std::fs::read_to_string(folder.join("chrome.said"))?;
    let profile = started.split("--user-data-dir=").nth(1).ok_or("no profile")?.trim();
    assert!(!Path::new(profile).exists(), "{profile}");
    let id = started.split(' ').next().unwrap_or_default();
    let runs = std::process::Command::new("kill").args(["-0", id]).output()?;
    assert!(!runs.status.success(), "{started}");
    std::fs::remove_dir_all(folder)?;
    client.end().await
}

#[tokio::test]
async fn what_does_not_fit_is_said_without_a_browser() -> Outcome {
    let mut client = Client::new(None, Some("/nowhere/chrome".into()));
    let hello = client
        .ask("initialize", json!({ "protocolVersion": "2025-06-18" }))
        .await?;
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    client
        .send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await?;
    let tools = client.ask("tools/list", json!({})).await?;
    let names: Vec<_> = tools["result"]["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|tool| &tool["name"])
        .collect();
    assert_eq!(names, ["open", "read", "click", "write", "press", "tab", "picture"]);
    for (tool, input, why) in [
        ("open", json!({ "url": "java\tscript:alert(1)" }), "script"),
        ("open", json!({ "url": "file:///etc/hosts" }), "--files"),
        ("open", json!({}), "does not fit"),
        ("click", json!({ "node": "one" }), "does not fit"),
        ("dance", json!({}), "no tool dance"),
    ] {
        let said = client.call(tool, input).await?;
        assert!(said.as_ref().is_err_and(|said| said.contains(why)), "{said:?}");
    }
    let said = client.call("open", json!({ "url": "https://a.example" })).await?;
    let expected = if cfg!(windows) { "Windows" } else { "--browser" };
    assert!(said.as_ref().is_err_and(|said| said.contains(expected)), "{said:?}");
    let unknown = client.ask("prompts/list", json!({})).await?;
    assert_eq!(unknown["error"]["code"], -32601);
    client.end().await
}
