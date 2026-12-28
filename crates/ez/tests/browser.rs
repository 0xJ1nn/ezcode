//! `ez browser` as an MCP client starts it. What it does with a page is tested in `ez-browser`.

use std::io::Write as _;
use std::process::{Command, Stdio};

type Fallible<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn ez(arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ez"));
    command
        .arg("browser")
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

#[test]
fn it_answers_on_its_output_and_ends_with_its_input() -> Fallible {
    let mut ez = ez(&[]).spawn()?;
    let mut input = ez.stdin.take().ok_or("no input")?;
    writeln!(
        input,
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{}}}}"#
    )?;
    writeln!(input, r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list"}}"#)?;
    drop(input);
    let done = ez.wait_with_output()?;
    assert!(done.status.success(), "{done:?}");
    let said = String::from_utf8(done.stdout)?;
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 2, "{said}");
    assert!(
        lines[0].contains("\"ez-browser\"") && lines[1].contains("\"picture\""),
        "{said}"
    );
    Ok(())
}

#[test]
fn a_wrong_option_is_said() -> Fallible {
    let done = ez(&["--time", "soon"]).output()?;
    assert_eq!(done.status.code(), Some(2));
    assert!(String::from_utf8(done.stderr)?.contains("--time"));
    Ok(())
}
