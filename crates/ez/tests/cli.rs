//! Process contract tests for the `ez` CLI binary.

use std::process::Command;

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
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_ez"))
            .arg(arg)
            .env("XDG_CONFIG_HOME", &home)
            .output();
        assert!(output.is_ok(), "{output:?}");
        output.map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    assert!(run("--version").is_ok_and(|text| text.starts_with("ez ")));
    assert!(run("--help").is_ok_and(|text| text.contains("Usage")));
    assert!(run("doctor").is_ok_and(|text| text.contains("invalid config")));
    let _ = std::fs::remove_dir_all(&home);
}
