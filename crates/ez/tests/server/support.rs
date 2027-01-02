//! A home of its own, and windows without a screen.

#[path = "model.rs"]
mod model;

use std::io::{BufRead, BufReader, Write};
use std::net::Shutdown;
#[cfg(windows)]
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use ez_protocol::{Config, Event, PermissionMode, SessionAction, UiAction, UiUpdate, WIRE};
use serde_json::{Value, json};

pub use model::Model;

pub type Fallible<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = TcpStream;

/// The file in the server's folder that is there while it can be reached.
#[cfg(unix)]
const DOOR: &str = "socket";
#[cfg(windows)]
const DOOR: &str = "address";

/// The folder the homes are in. The path of a socket may have about a hundred characters, and the temporary
/// folder of macOS takes half.
fn homes() -> PathBuf {
    if cfg!(unix) {
        PathBuf::from("/tmp")
    } else {
        std::env::temp_dir()
    }
}

/// Long enough for a slow machine; a test that works never waits for it.
pub const PATIENCE: Duration = Duration::from_secs(20);

/// One user's folders, and the model they talk to.
pub struct Home {
    pub root: PathBuf,
    pub model: Model,
}

impl Home {
    pub fn new(name: &str) -> Fallible<Self> {
        let root = homes().join(format!("ez-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["bin", "work", "config/ezcode", "cache/ezcode", "state"] {
            std::fs::create_dir_all(root.join(dir))?;
        }
        let home = Self {
            // On macOS the temporary folder is a link. On Windows the real path has a prefix no program types.
            root: if cfg!(unix) { root.canonicalize()? } else { root },
            model: Model::new()?,
        };
        // A list of models this fresh is not asked for again.
        std::fs::write(
            home.root.join("cache/ezcode/catalog-7.json"),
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

    /// The file that is there while the server can be reached.
    pub fn door(&self) -> PathBuf {
        self.root.join("state/ezcode/server").join(DOOR)
    }

    #[cfg(unix)]
    fn connect(&self) -> Fallible<Stream> {
        Ok(Stream::connect(self.door())?)
    }

    #[cfg(windows)]
    fn connect(&self) -> Fallible<Stream> {
        let port: u16 = std::fs::read_to_string(self.door())?.parse()?;
        let token = std::fs::read_to_string(self.root.join("state/ezcode/server/token"))?;
        let mut stream = Stream::connect(("127.0.0.1", port))?;
        writeln!(stream, "{token}")?;
        Ok(stream)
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
        let mut variables = vec![
            ("HOME", at("")),
            ("XDG_CONFIG_HOME", at("config")),
            ("XDG_CACHE_HOME", at("cache")),
            ("XDG_STATE_HOME", at("state")),
            ("XDG_DATA_HOME", at("data")),
            // Programs a test puts in `bin` come first.
            ("PATH", self.path()),
            ("TERM", "xterm-256color".to_owned()),
            // Nothing in a test leaves this computer.
            ("HTTPS_PROXY", "http://127.0.0.1:9".to_owned()),
        ];
        // Windows programs do not start without these.
        for name in ["SystemRoot", "TEMP", "PATHEXT"] {
            variables.extend(std::env::var(name).ok().map(|value| (name, value)));
        }
        let owned = |(name, value): (&str, String)| (name.to_owned(), value);
        variables.into_iter().map(owned).collect()
    }

    fn path(&self) -> String {
        let bin = self.root.join("bin");
        if cfg!(unix) {
            return format!("{}:/usr/bin:/bin", bin.display());
        }
        format!("{};{}", bin.display(), std::env::var("PATH").unwrap_or_default())
    }

    pub fn ez(&self, args: &[&str]) -> Command {
        self.program(Path::new(env!("CARGO_BIN_EXE_ez")), args)
    }

    /// Runs `ezcode`, the same program under its package name.
    #[allow(dead_code)]
    pub fn ezcode(&self, args: &[&str]) -> Command {
        self.program(Path::new(env!("CARGO_BIN_EXE_ezcode")), args)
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
    #[cfg(unix)]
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
        self.window_of(WIRE, 0)
    }

    /// Opens a window that was started with this config.
    pub fn window_with(&self, config: &Config) -> Fallible<Window> {
        self.open(WIRE, 0, config)
    }

    /// Opens a window that has no engine in it: the server reads the config files for it.
    pub fn window_without_files(&self) -> Fallible<Window> {
        let nothing = Config::default();
        self.start_with(
            WIRE,
            0,
            &json!({
                "cfg": nothing, "saved": nothing, "cwd": self.work(), "env": self.variables(), "opens_left": true,
                "reads_files": true,
            }),
        )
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
        self.start_with(wire, stamp, &start)
    }

    fn start_with(&self, wire: u32, stamp: u64, start: &Value) -> Fallible<Window> {
        let mut stream = self.connect()?;
        let hello = json!({ "wire": wire, "program": "/new/ez", "stamp": stamp, "wants": "window" });
        writeln!(stream, "{hello}\n{start}")?;
        let mut lines = BufReader::new(stream.try_clone()?).lines();
        let welcome: Value = serde_json::from_str(&lines.next().ok_or("no welcome")??)?;
        assert_eq!(welcome["wire"], WIRE);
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
    stream: Stream,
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
