//! Provider configuration through the CLI, against a local listener and from config files.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

struct Question {
    path: String,
    authorization: Option<String>,
}

struct Listener {
    address: String,
    asked: Receiver<Question>,
}

impl Listener {
    fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}/v1", listener.local_addr()?);
        let (sender, asked) = channel();
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let Ok(reader) = stream.try_clone() else {
                    continue;
                };
                let Ok(question) = read(reader) else {
                    continue;
                };
                let _ = respond(stream);
                let _ = sender.send(question);
            }
        });
        Ok(Self { address, asked })
    }

    fn question(&self) -> Result<Question, String> {
        self.asked
            .recv_timeout(Duration::from_secs(10))
            .map_err(|error| error.to_string())
    }
}

fn read(stream: TcpStream) -> std::io::Result<Question> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
    let mut length = 0;
    let mut authorization = None;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap_or(0);
            }
            if name.eq_ignore_ascii_case("authorization") {
                authorization = Some(value.trim().to_owned());
            }
        }
        if header.trim().is_empty() {
            break;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Question { path, authorization })
}

fn respond(mut stream: TcpStream) -> std::io::Result<()> {
    let chunk = r#"{"choices":[{"delta":{"content":"pong"},"finish_reason":null}]}"#;
    let end = r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#;
    let body = format!("data: {chunk}\n\ndata: {end}\n\ndata: [DONE]\n\n");
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(format!("{head}{body}").as_bytes())
}

struct Place(PathBuf);

impl Place {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ez-provider-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["work", "config/ezcode", "cache/ezcode", "state", "bin"] {
            let _ = std::fs::create_dir_all(root.join(dir));
        }
        let place = Self(root);
        place.file("cache/ezcode/catalog-7.json", r#"{"models":[],"providers":[]}"#);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            place.file("bin/secret-tool", "#!/bin/sh\necho 'no keyring here' >&2\nexit 1\n");
            let tool = place.0.join("bin/secret-tool");
            let _ = std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755));
        }
        place
    }

    fn file(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        let _ = path.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(path, text);
    }

    fn config(&self, text: &str) {
        self.file("config/ezcode/config.jsonc", text);
    }

    fn ez(&self, args: &[&str], env: &[(&str, &str)]) -> Result<Output, String> {
        let root = self.0.display().to_string();
        let mut command = Command::new(env!("CARGO_BIN_EXE_ez"));
        command
            .args(args)
            .current_dir(self.0.join("work"))
            .env_clear()
            .env("HOME", &root)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .env("XDG_STATE_HOME", self.0.join("state"))
            .env("PATH", format!("{root}/bin:/usr/bin:/bin"))
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            // Windows programs do not start without this one.
            .envs(std::env::var_os("SystemRoot").map(|folder| ("SystemRoot", folder)))
            .envs(env.iter().copied())
            .stdin(Stdio::null());
        command.output().map_err(|error| error.to_string())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text(output: &Output) -> (String, String, Option<i32>) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code(),
    )
}

#[test]
fn a_custom_provider_from_config_sends_its_key_and_path() -> Result<(), String> {
    let listener = Listener::start().map_err(|error| error.to_string())?;
    let place = Place::new("config");
    place.config(&format!(
        r#"{{
            "provider": "acme",
            "model": "m",
            "providers": {{
                "acme": {{
                    "base_url": "{}",
                    "format": "chat",
                    "key_env": "ACME_TEST_KEY"
                }}
            }}
        }}"#,
        listener.address
    ));
    let output = place.ez(&["-p", "hi"], &[("ACME_TEST_KEY", "config-secret")])?;
    let (out, err, code) = text(&output);
    assert_eq!((out.as_str(), code), ("pong\n", Some(0)), "{err}");
    let question = listener.question()?;
    assert_eq!(question.path, "/v1/chat/completions");
    assert_eq!(question.authorization.as_deref(), Some("Bearer config-secret"));
    Ok(())
}

#[test]
fn flags_override_the_configured_address_and_name_the_key_variable() -> Result<(), String> {
    let listener = Listener::start().map_err(|error| error.to_string())?;
    let place = Place::new("flags");
    place.config(
        r#"{
            "provider": "other",
            "model": "x",
            "providers": { "acme": { "base_url": "https://unused.example/v1" } }
        }"#,
    );
    let output = place.ez(
        &[
            "--model",
            "acme/m",
            "--base-url",
            &listener.address,
            "--key-env",
            "FLAG_KEY",
            "-p",
            "hi",
        ],
        &[("FLAG_KEY", "flag-secret")],
    )?;
    let (out, err, code) = text(&output);
    assert_eq!((out.as_str(), code), ("pong\n", Some(0)), "{err}");
    let question = listener.question()?;
    assert_eq!(question.path, "/v1/chat/completions");
    assert_eq!(question.authorization.as_deref(), Some("Bearer flag-secret"));
    Ok(())
}

#[test]
fn a_provider_without_a_key_opens_the_way_to_login() -> Result<(), String> {
    let place = Place::new("nokey");
    place.config(
        r#"{
            "provider": "mytestsrv",
            "model": "m",
            "providers": { "mytestsrv": { "base_url": "https://models.example/v1" } }
        }"#,
    );
    let (_, err, code) = text(&place.ez(&["-p", "hi"], &[])?);
    assert_eq!(code, Some(1), "{err}");
    assert!(
        err.contains("No API key") && err.contains("/login") && err.contains("MYTESTSRV_API_KEY"),
        "{err}"
    );
    Ok(())
}

#[test]
fn a_provider_without_an_address_says_where_to_set_one() -> Result<(), String> {
    let place = Place::new("noaddress");
    place.config(r#"{"provider": "mytestsrv", "model": "m"}"#);
    let (_, err, code) = text(&place.ez(&["-p", "hi"], &[])?);
    assert_eq!(code, Some(1), "{err}");
    assert!(
        err.contains("does not know where mytestsrv is")
            && err.contains("providers.mytestsrv.base_url")
            && err.contains("--base-url"),
        "{err}"
    );
    Ok(())
}

#[test]
fn a_key_is_never_sent_over_plain_http_to_another_host() -> Result<(), String> {
    let place = Place::new("http");
    place.config(
        r#"{
            "provider": "mytestsrv",
            "model": "m",
            "providers": {
                "mytestsrv": { "base_url": "http://models.example/v1", "key_env": "MY_KEY" }
            }
        }"#,
    );
    let (_, err, code) = text(&place.ez(&["-p", "hi"], &[("MY_KEY", "secret")])?);
    assert_eq!(code, Some(1), "{err}");
    assert!(
        err.contains("plain http") && err.contains("https or a local address"),
        "{err}"
    );
    Ok(())
}

#[test]
fn an_api_key_argument_is_refused_for_people_and_scripts_alike() -> Result<(), String> {
    for arguments in [
        &["--api-key", "secret", "-p", "hi"][..],
        &["--api-key=secret"][..],
        &["--api-key", "secret"][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ez"))
            .args(arguments)
            .output()
            .map_err(|error| error.to_string())?;
        let (_, err, code) = text(&output);
        assert_eq!(code, Some(2), "{arguments:?}: {err}");
        assert!(
            err.contains("visible to other programs") && err.contains("--key-env"),
            "{arguments:?}: {err}"
        );
    }
    Ok(())
}

#[test]
fn a_key_in_place_of_a_variable_name_is_refused_and_not_repeated() -> Result<(), String> {
    let output = Command::new(env!("CARGO_BIN_EXE_ez"))
        .args(["--key-env", "sk-hunter2", "-p", "hi"])
        .output()
        .map_err(|error| error.to_string())?;
    let (_, err, code) = text(&output);
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("name of an environment variable"), "{err}");
    assert!(!err.contains("hunter2"), "{err}");
    Ok(())
}

#[test]
fn help_lists_the_address_and_key_variable_flags() -> Result<(), String> {
    let output = Command::new(env!("CARGO_BIN_EXE_ez"))
        .arg("--help")
        .output()
        .map_err(|error| error.to_string())?;
    let (out, err, code) = text(&output);
    assert_eq!(code, Some(0), "{err}");
    assert!(
        out.contains("--base-url <url>") && out.contains("--key-env <NAME>"),
        "{out}"
    );
    assert!(!out.contains("--api-key"), "{out}");
    Ok(())
}

#[test]
fn flags_for_a_resumed_session_apply_to_its_own_provider() -> Result<(), String> {
    let first = Listener::start().map_err(|error| error.to_string())?;
    let second = Listener::start().map_err(|error| error.to_string())?;
    let place = Place::new("resume-flags");
    place.config(&format!(
        r#"{{"provider":"lab","model":"old","base_url":"{}"}}"#,
        first.address
    ));
    let (out, err, code) = text(&place.ez(&["-p", "hi"], &[])?);
    assert_eq!((out.as_str(), code), ("pong\n", Some(0)), "{err}");
    let id = std::fs::read_dir(place.0.join("state/ezcode/sessions"))
        .map_err(|error| error.to_string())?
        .flatten()
        .find_map(|entry| {
            let path = entry.path();
            (path.extension().is_some_and(|kind| kind == "jsonl"))
                .then(|| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
                .flatten()
        })
        .ok_or_else(|| "no session log".to_owned())?;
    place.config(r#"{"provider":"other","model":"x"}"#);
    let output = place.ez(
        &[
            "-p",
            "--no-session",
            "-r",
            &id,
            "--base-url",
            &second.address,
            "--key-env",
            "FLAG_KEY",
            "again",
        ],
        &[("FLAG_KEY", "flag-secret")],
    )?;
    let (out, err, code) = text(&output);
    assert_eq!((out.as_str(), code), ("pong\n", Some(0)), "{err}");
    let question = second.question()?;
    assert_eq!(question.path, "/v1/chat/completions");
    assert_eq!(question.authorization.as_deref(), Some("Bearer flag-secret"));
    Ok(())
}

// Only on Linux is the keyring a program that a test can replace.
#[cfg(target_os = "linux")]
#[test]
fn doctor_shows_a_saved_key_of_a_provider_that_is_not_in_use() -> Result<(), String> {
    let place = Place::new("saved-key");
    place.file("bin/secret-tool", "#!/bin/sh\necho a-key\n");
    place.file("state/ezcode/saved-keys", "anthropic\n");
    let said = String::from_utf8_lossy(&place.ez(&["doctor"], &[])?.stdout).into_owned();
    let row = said
        .lines()
        .find(|line| line.contains(" anthropic "))
        .unwrap_or_default();
    assert!(row.contains("configured"), "{said}");
    Ok(())
}

#[test]
fn a_provider_reads_its_documented_environment_variable() -> Result<(), String> {
    let listener = Listener::start().map_err(|error| error.to_string())?;
    let place = Place::new("official-env");
    place.config(&format!(
        r#"{{"provider":"togetherai","model":"m","providers":{{"togetherai":{{"base_url":"{}"}}}}}}"#,
        listener.address
    ));
    let output = place.ez(&["-p", "hi"], &[("TOGETHER_API_KEY", "together-secret")])?;
    let (out, err, code) = text(&output);
    assert_eq!((out.as_str(), code), ("pong\n", Some(0)), "{err}");
    let question = listener.question()?;
    assert_eq!(question.path, "/v1/chat/completions");
    assert_eq!(question.authorization.as_deref(), Some("Bearer together-secret"));
    Ok(())
}
