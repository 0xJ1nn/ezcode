//! A home of its own, a model that answers when the test says so, and windows without a screen.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use ez_core::{Config, PermissionMode};
use ez_protocol::Event;
use ez_tui::{SessionAction, UiAction, UiUpdate};
use serde_json::{Value, json};

pub type Fallible<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Long enough for a slow machine; a test that works never waits for it.
const PATIENCE: Duration = Duration::from_secs(20);

/// One user's folders, and the model they talk to.
pub struct Home {
    pub root: PathBuf,
    pub model: Model,
}

impl Home {
    pub fn new(name: &str) -> Fallible<Self> {
        // The path of a socket may have about a hundred characters, and the temporary folder of macOS takes half.
        let root = Path::new("/tmp").join(format!("ez-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["bin", "work", "config/ezcode", "cache/ezcode", "state"] {
            std::fs::create_dir_all(root.join(dir))?;
        }
        let home = Self {
            root: root.canonicalize()?,
            model: Model::new()?,
        };
        // A list of models this fresh is not asked for again.
        std::fs::write(
            home.root.join("cache/ezcode/catalog-6.json"),
            r#"{"models":[],"providers":[]}"#,
        )?;
        std::fs::write(
            home.root.join("config/ezcode/config.jsonc"),
            serde_json::to_vec(&home.config())?,
        )?;
        Ok(home)
    }

    pub fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    pub fn socket(&self) -> PathBuf {
        self.root.join("state/ezcode/server/socket")
    }

    pub fn config(&self) -> Config {
        let mut config = Config {
            provider: "lab".to_owned(),
            model: "scripted".to_owned(),
            base_url: Some(self.model.address.clone()),
            onboarded: true,
            ..Config::default()
        };
        config.permissions.mode = PermissionMode::Build;
        config.permissions.sandbox = false;
        config
    }

    pub fn variables(&self) -> Vec<(String, String)> {
        let at = |dir: &str| self.root.join(dir).display().to_string();
        [
            ("HOME", at("")),
            ("XDG_CONFIG_HOME", at("config")),
            ("XDG_CACHE_HOME", at("cache")),
            ("XDG_STATE_HOME", at("state")),
            // Programs a test puts in `bin` come first.
            ("PATH", format!("{}:/usr/bin:/bin", at("bin"))),
            ("TERM", "xterm-256color".to_owned()),
            // Nothing in a test leaves this computer.
            ("HTTPS_PROXY", "http://127.0.0.1:9".to_owned()),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .to_vec()
    }

    pub fn ez(&self, args: &[&str]) -> Command {
        self.program(Path::new(env!("CARGO_BIN_EXE_ez")), args)
    }

    fn program(&self, program: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        command
            .args(args)
            .env_clear()
            .envs(self.variables())
            .current_dir(self.work());
        command
    }

    pub fn run(&self, args: &[&str]) -> Fallible<String> {
        Ok(String::from_utf8(self.ez(args).output()?.stdout)?)
    }

    /// Waits for the server a terminal started to end by itself.
    pub fn stopped(&self) -> Fallible {
        let since = Instant::now();
        while !self.run(&["server"])?.contains("is not running") {
            if since.elapsed() > PATIENCE {
                return Err("the server is still there".into());
            }
        }
        Ok(())
    }

    /// Starts a server and waits for its word that it listens.
    pub fn serve(&self, program: &Path) -> Fallible<Server> {
        let mut child = self
            .program(program, &["server", "run"])
            .stdout(Stdio::piped())
            .spawn()?;
        let mut word = String::new();
        BufReader::new(child.stdout.take().ok_or("no output")?).read_line(&mut word)?;
        assert_eq!(word, "ready\n");
        Ok(Server(child))
    }

    pub fn server(&self) -> Fallible<Server> {
        self.serve(Path::new(env!("CARGO_BIN_EXE_ez")))
    }

    /// Opens a window as this version of ez does.
    pub fn window(&self) -> Fallible<Window> {
        self.window_of(6, 0)
    }

    /// Opens a window that was started with this config.
    pub fn window_with(&self, config: &Config) -> Fallible<Window> {
        self.open(6, 0, config)
    }

    /// Opens a window of an ez that speaks `wire` and was written at `stamp`.
    pub fn window_of(&self, wire: u32, stamp: u64) -> Fallible<Window> {
        self.open(wire, stamp, &self.config())
    }

    fn open(&self, wire: u32, stamp: u64, config: &Config) -> Fallible<Window> {
        let mut variables = self.variables();
        variables.extend([("MARK", "from this window"), ("QUIET_API_KEY", "a-key")].map(|(k, v)| (k.into(), v.into())));
        let start = json!({
            "cfg": config, "saved": config, "cwd": self.work(), "env": variables, "opens_left": true,
        });
        let mut stream = UnixStream::connect(self.socket())?;
        let hello = json!({ "wire": wire, "program": "/new/ez", "stamp": stamp, "wants": "window" });
        writeln!(stream, "{hello}\n{start}")?;
        let mut lines = BufReader::new(stream.try_clone()?).lines();
        let welcome: Value = serde_json::from_str(&lines.next().ok_or("no welcome")??)?;
        assert_eq!(welcome["wire"], 6);
        let (sender, news) = channel();
        std::thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let read = serde_json::from_str::<Value>(&line);
                if read.is_ok_and(|news| sender.send(news).is_err()) {
                    return;
                }
            }
        });
        Ok(Window { stream, news })
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = self.ez(&["server", "stop"]).output();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A server process, ended with the test whatever comes.
pub struct Server(pub Child);

impl Server {
    /// Waits for the server to end by itself.
    pub fn ends(&mut self) -> Fallible {
        let since = Instant::now();
        while self.0.try_wait()?.is_none() {
            if since.elapsed() > PATIENCE {
                return Err("the server is still there".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// One end of the socket.
pub struct Window {
    stream: UnixStream,
    news: Receiver<Value>,
}

impl Drop for Window {
    fn drop(&mut self) {
        // The thread that reads holds the connection open too.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

impl Window {
    pub fn act(&mut self, action: &UiAction) -> Fallible {
        writeln!(self.stream, "{}", serde_json::to_string(action)?)?;
        Ok(())
    }

    pub fn tell(&mut self, session: &str, action: SessionAction) -> Fallible {
        self.act(&UiAction::Session(session.to_owned(), action))
    }

    /// The next line that is not an update, such as the server's goodbye.
    pub fn word(&self) -> Fallible<Value> {
        loop {
            let news = self.news.recv_timeout(PATIENCE)?;
            if news.get("Update").is_none() {
                return Ok(news);
            }
        }
    }

    /// Takes every update that has arrived so far without waiting for another.
    pub fn waiting(&self) -> Vec<Value> {
        let mut updates = Vec::new();
        while let Ok(news) = self.news.try_recv() {
            updates.push(news);
        }
        updates
    }

    /// Waits for the first update that `wanted` makes something of.
    pub fn until<T>(&self, wanted: impl Fn(UiUpdate) -> Option<T>) -> Fallible<T> {
        let mut heard = Vec::new();
        loop {
            let news = self.news.recv_timeout(PATIENCE);
            let mut news = news.map_err(|error| format!("{error}, after {heard:#?}"))?;
            heard.push(news.to_string());
            if let Some(update) = news.get_mut("Update").map(Value::take)
                && let Some(found) = wanted(serde_json::from_value(update)?)
            {
                return Ok(found);
            }
        }
    }

    /// Waits until the session has said this.
    pub fn hears(&self, text: &str) -> Fallible {
        self.until(|update| match update {
            UiUpdate::Event(Event::MessageDelta { text: said, .. }) if said.contains(text) => Some(()),
            _ => None,
        })
    }

    /// Closes the window, and waits until the server has seen it.
    pub fn close(self) -> Fallible {
        self.stream.shutdown(Shutdown::Write)?;
        while self.news.recv_timeout(PATIENCE).is_ok() {}
        Ok(())
    }

    /// Whether the server closes the connection without another word.
    pub fn is_closed(&self) -> bool {
        self.news.recv_timeout(PATIENCE).is_err()
    }
}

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
    fn new() -> Fallible<Self> {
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
        let mut reply = self.begin("")?;
        let arguments = json!({ "command": command }).to_string();
        let call = json!({ "index": 0, "id": "c-1", "function": { "name": "shell", "arguments": arguments } });
        reply.delta(&json!({ "tool_calls": [call] }), None)?;
        reply.delta(&json!({}), Some("tool_calls"))?;
        write!(reply.stream, "data: [DONE]\n\n")?;
        Ok(())
    }
}
