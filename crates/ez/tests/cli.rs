//! The command's process contract: what each stream carries and the code it exits with.

use std::process::Command;

/// Runs `ez` with the given arguments and returns its stdout, stderr and exit code.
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
        ez(&["--version"]).map_err(|error| error.to_string()),
        Ok((format!("ez {}\n", env!("CARGO_PKG_VERSION")), String::new(), Some(0)))
    );
}

#[test]
fn any_other_argument_reports_the_command_line_is_not_built_and_exits_two() {
    let expected = Ok((String::new(), "ez: not built yet\n".to_owned(), Some(2)));
    assert_eq!(ez(&[]).map_err(|error| error.to_string()), expected);
    assert_eq!(ez(&["--help"]).map_err(|error| error.to_string()), expected);
}
