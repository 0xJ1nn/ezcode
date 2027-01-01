//! Process contract tests for the `ez` CLI binary.

use std::process::{Command, Stdio};

/// Runs `ez` with the given arguments and returns stdout, stderr, and exit code.
fn ez(arguments: &[&str]) -> Result<(String, String, Option<i32>), String> {
    let output = Command::new(env!("CARGO_BIN_EXE_ez"))
        .args(arguments)
        .output()
        .map_err(|error| error.to_string())?;
    Ok((
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code(),
    ))
}

#[test]
fn version_goes_to_stdout_and_exits_zero() {
    assert_eq!(
        ez(&["--version"]),
        Ok((format!("ez {}\n", env!("CARGO_PKG_VERSION")), String::new(), Some(0)))
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_system_without_certificates_is_told_what_to_install() -> Result<(), String> {
    for arguments in [&["update"][..], &["--model", "ollama/any", "-p", "hi"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_ez"))
            .args(arguments)
            .env("SSL_CERT_FILE", "/missing")
            .env("SSL_CERT_DIR", "/missing")
            .output()
            .map_err(|error| error.to_string())?;
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(said.contains("ca-certificates"), "{arguments:?} said {said}");
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn doctor_says_that_no_keyring_runs_and_asks_it_only_once() -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("ez-no-keyring-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let (tool, asked) = (dir.join("secret-tool"), dir.join("asked"));
    // Fails the way the real one does without a keyring.
    let script = format!(
        "#!/bin/sh\necho x >> '{}'\necho 'secret-tool: Timeout was reached' >&2\nexit 1\n",
        asked.display()
    );
    std::fs::write(&tool, script)?;
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755))?;
    let output = Command::new(env!("CARGO_BIN_EXE_ez"))
        .arg("doctor")
        .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
        .env("MISTRAL_API_KEY", "a-key")
        .output()?;
    let times = std::fs::read_to_string(&asked)?.lines().count();
    std::fs::remove_dir_all(&dir)?;
    let said = String::from_utf8_lossy(&output.stdout);
    let row = |name: &str| said.lines().find(|line| line.contains(name)).unwrap_or_default();
    assert!(
        row(" keychain ").contains("WARN") && said.contains("no keyring is running here"),
        "{said}"
    );
    assert!(row(" mistral ").contains("key found in MISTRAL_API_KEY"), "{said}");
    assert_eq!(times, 1);
    Ok(())
}

#[test]
fn doctor_asks_a_server_on_this_computer_without_its_key() -> std::io::Result<()> {
    use std::io::{BufRead, BufReader, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0")?;
    let address = server.local_addr()?;
    let request = std::thread::spawn(move || -> std::io::Result<String> {
        let (mut stream, _) = server.accept()?;
        let head: Vec<String> = BufReader::new(stream.try_clone()?)
            .lines()
            .map_while(Result::ok)
            .take_while(|line| !line.is_empty())
            .collect();
        let body = r#"{"data":[{"id":"small"}]}"#;
        write!(
            stream,
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        )?;
        Ok(head.join("\n"))
    });
    let home = std::env::temp_dir().join(format!("ez-doctor-{}", std::process::id()));
    std::fs::create_dir_all(home.join("ezcode"))?;
    let config = format!(r#"{{"providers":{{"acme":{{"base_url":"http://{address}/v1","key_env":"ACME_TEST"}}}}}}"#);
    std::fs::write(home.join("ezcode/config.jsonc"), config)?;
    let output = Command::new(env!("CARGO_BIN_EXE_ez"))
        .arg("doctor")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env("ACME_TEST", "a-secret-key")
        .output()?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    std::fs::remove_dir_all(&home)?;
    assert!(said.contains("acme"), "{said}");
    let head = request
        .join()
        .map_err(|_| std::io::Error::other("the server failed"))??;
    assert!(head.starts_with("GET /v1/models"), "{head}");
    assert!(!head.contains("a-secret-key"), "{head}");
    Ok(())
}

#[test]
fn help_doctor_and_schema_exit_zero() {
    let help = ez(&["--help"]);
    assert!(help.is_ok_and(|(out, _, code)| code == Some(0) && out.contains("ez -p")));

    let doctor = ez(&["doctor"]);
    assert!(doctor.is_ok_and(|(out, _, code)| code == Some(0) && out.contains("terminal")));

    let schema = ez(&["schema"]);
    assert!(schema.is_ok_and(|(out, _, code)| code == Some(0) && out.contains("\"properties\"")));
}

#[test]
fn a_terminal_that_reports_no_24_bit_colour_gets_the_way_to_use_its_own() -> Result<(), String> {
    for (colours, helped) in [("", true), ("truecolor", false)] {
        let output = Command::new(env!("CARGO_BIN_EXE_ez"))
            .arg("doctor")
            .env("COLORTERM", colours)
            .output()
            .map_err(|error| error.to_string())?;
        let said = String::from_utf8_lossy(&output.stdout);
        assert_eq!(said.contains("ez --look term16"), helped, "{colours:?} said {said}");
    }
    Ok(())
}

#[test]
fn unknown_argument_exits_two() {
    let bad = ez(&["--not-a-flag"]);
    assert!(bad.is_ok_and(|(_, err, code)| code == Some(2) && err.contains("unknown argument")));
}

#[test]
fn without_a_terminal_it_says_so() {
    for arguments in [&[][..], &["--resume", "s-1"], &["setup"]] {
        let (stdout, stderr, code) = ez(arguments).unwrap_or_default();
        assert_eq!((stdout.as_str(), code), ("", Some(1)), "{arguments:?}");
        assert!(
            stderr.contains("needs a terminal") && stderr.contains("ez -p"),
            "{stderr}"
        );
    }
}

#[test]
fn a_broken_config_keeps_neither_version_nor_doctor_from_running() {
    let home = std::env::temp_dir().join(format!("ez-broken-config-{}", std::process::id()));
    let _ = std::fs::create_dir_all(home.join("ezcode"));
    assert!(std::fs::write(home.join("ezcode/config.jsonc"), "{ \"look\": ").is_ok());
    let run = |arg: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_ez"))
            .arg(arg)
            .stdin(Stdio::null())
            .env("XDG_CONFIG_HOME", &home)
            .output()
            .ok()?;
        Some((
            String::from_utf8_lossy(&output.stdout).into_owned(),
            output.status.code(),
        ))
    };
    assert!(run("--version").is_some_and(|(text, code)| code == Some(0) && text.starts_with("ez ")));
    assert!(run("--help").is_some_and(|(text, code)| code == Some(0) && text.contains("Usage")));
    assert!(run("doctor").is_some_and(|(text, code)| code == Some(1) && text.contains("invalid config")));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn doctor_escapes_terminal_controls_from_a_project_config_error() -> std::io::Result<()> {
    let root = std::env::temp_dir().join(format!("ez-doctor-escape-{}", std::process::id()));
    let (home, work) = (root.join("home"), root.join("work"));
    std::fs::create_dir_all(home.join("ezcode"))?;
    std::fs::create_dir_all(work.join(".ez"))?;
    let config = r#"{"look":"\u001b]52;c;ZWNobyBoaQ==\u0007\nsetup      OK fake"}"#;
    std::fs::write(work.join(".ez/config.jsonc"), config)?;
    let output = Command::new(env!("CARGO_BIN_EXE_ez"))
        .arg("doctor")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("TERM", "dumb")
        .stdin(Stdio::null())
        .current_dir(&work)
        .output()?;
    let _ = std::fs::remove_dir_all(&root);
    let said = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(!said.contains('\x1b') && !said.contains('\x07'), "{said:?}");
    assert!(said.contains("\\u{1b}") && said.contains("\\u{7}"), "{said:?}");
    assert!(
        said.lines()
            .any(|line| line.starts_with("setup") && line.contains("invalid config") && line.contains("fake")),
        "the escaped error should stay on its own line: {said:?}"
    );
    assert!(
        !said.lines().any(|line| line.starts_with("setup      OK fake")),
        "{said:?}"
    );
    Ok(())
}

#[test]
fn doctor_detects_derived_and_alternate_keys_without_duplicate_or_empty_providers() -> std::io::Result<()> {
    let home = std::env::temp_dir().join(format!("ez-doctor-keys-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    for dir in ["config/ezcode", "cache/ezcode", "state/ezcode"] {
        std::fs::create_dir_all(home.join(dir))?;
    }
    let catalog = r#"{
        "models": [
            {"provider":"google","id":"gemini-2.5","label":"Gemini 2.5","context_window":1000000,"local":false,"supports_tools":true},
            {"provider":"vercel","id":"v-1","label":"V1","context_window":128000,"local":false,"supports_tools":true},
            {"provider":"perplexity-agent","id":"sonar","label":"Sonar","context_window":128000,"local":false,"supports_tools":true}
        ],
        "providers": [
            {"id":"google","name":"Google","address":null,"format":"gemini","key_env":"GOOGLE_API_KEY"},
            {"id":"vercel","name":"Vercel AI Gateway","address":null,"format":"chat","key_env":"AI_GATEWAY_API_KEY"},
            {"id":"perplexity","name":"Perplexity","address":null,"format":"chat","key_env":"PERPLEXITY_API_KEY"},
            {"id":"perplexity-agent","name":"Perplexity Agent","address":"https://api.perplexity.ai/v1","format":"responses","key_env":null}
        ]
    }"#;
    std::fs::write(home.join("cache/ezcode/catalog-7.json"), catalog)?;
    let output = Command::new(env!("CARGO_BIN_EXE_ez"))
        .arg("doctor")
        .env_clear()
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("GEMINI_API_KEY", "g-test-key")
        .env("VERCEL_API_KEY", "v-test-key")
        .env("PERPLEXITY_API_KEY", "p-test-key")
        .output()?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&home);
    let model_row = |name: &str| {
        said.lines()
            .find(|line| line.starts_with("models") && line.split_whitespace().nth(2) == Some(name))
    };
    assert!(
        model_row("google").is_some_and(|line| line.contains("key found in GEMINI_API_KEY")),
        "{said}"
    );
    assert!(model_row("gemini").is_none(), "gemini alias must not auto-show: {said}");
    assert!(
        model_row("vercel").is_some_and(|line| line.contains("key found in VERCEL_API_KEY")),
        "{said}"
    );
    assert!(
        model_row("perplexity-agent").is_some_and(|line| line.contains("key found in PERPLEXITY_API_KEY")),
        "{said}"
    );
    assert!(
        model_row("perplexity").is_none(),
        "empty listed perplexity provider must not auto-show: {said}"
    );
    Ok(())
}

#[test]
fn cwd_flag_applies_to_mcp_hooks_and_skills() -> std::io::Result<()> {
    let root = std::env::temp_dir().join(format!("ez-cwd-subcommands-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (home, elsewhere, project) = (root.join("home"), root.join("elsewhere"), root.join("project"));
    std::fs::create_dir_all(home.join("ezcode"))?;
    std::fs::create_dir_all(&elsewhere)?;
    std::fs::create_dir_all(project.join(".ez/skills/local-demo"))?;
    std::fs::write(
        project.join(".mcp.json"),
        r#"{"mcpServers":{"demo-srv":{"command":"echo"}}}"#,
    )?;
    std::fs::write(
        project.join(".ez/config.jsonc"),
        r#"{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo hi"}]}]}}"#,
    )?;
    std::fs::write(
        project.join(".ez/skills/local-demo/SKILL.md"),
        "---\nname: local-demo\ndescription: demo skill\n---\nBody\n",
    )?;
    let run = |sub: &str| -> std::io::Result<String> {
        let out = Command::new(env!("CARGO_BIN_EXE_ez"))
            .args(["-C", project.to_str().unwrap_or_default(), sub])
            .current_dir(&elsewhere)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &home)
            .env("XDG_CACHE_HOME", root.join("cache"))
            .env("XDG_STATE_HOME", root.join("state"))
            .stdin(Stdio::null())
            .output()?;
        assert!(
            out.status.success(),
            "{sub} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let mcp_out = run("mcp")?;
    let hooks_out = run("hooks")?;
    let skills_out = run("skills")?;
    let _ = std::fs::remove_dir_all(&root);
    assert!(mcp_out.contains("demo-srv"), "mcp ignored -C: {mcp_out}");
    assert!(hooks_out.contains("echo hi"), "hooks ignored -C: {hooks_out}");
    assert!(skills_out.contains("local-demo"), "skills ignored -C: {skills_out}");
    Ok(())
}

#[path = "cli/network.rs"]
mod network;
