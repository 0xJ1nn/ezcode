//! `ez browser` as an MCP client starts it. What it does with a page is tested in `ez-browser`.

use std::io::{BufRead, BufReader, Read as _, Write as _};
use std::net::TcpListener;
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

/// One answer of the driver, which it writes on one line.
fn answer(output: &mut impl BufRead) -> Fallible<String> {
    let mut line = String::new();
    output.read_line(&mut line)?;
    Ok(line)
}

/// The profiles that drivers of this process number left in the folder for temporary files.
fn profiles(id: u32) -> Fallible<usize> {
    let start = format!("ez-browser-{id}-");
    let files = std::fs::read_dir(std::env::temp_dir())?.flatten();
    Ok(files
        .filter(|file| file.file_name().to_string_lossy().starts_with(&start))
        .count())
}

#[test]
fn it_opens_a_page_and_leaves_no_profile() -> Fallible {
    let site = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/", site.local_addr()?);
    std::thread::spawn(move || {
        for mut stream in site.incoming().flatten() {
            let _ = stream.read(&mut [0; 4096]);
            let page = "<title>Hall</title><button>Knock</button>";
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close";
            let _ = write!(stream, "{head}\r\nContent-Length: {}\r\n\r\n{page}", page.len());
        }
    });
    let mut ez = ez(&[]).spawn()?;
    let id = ez.id();
    let mut input = ez.stdin.take().ok_or("no input")?;
    let mut output = BufReader::new(ez.stdout.take().ok_or("no output")?);
    writeln!(
        input,
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"open","arguments":{{"url":"{address}"}}}}}}"#
    )?;
    let said = answer(&mut output)?;
    if said.contains("no Chrome or Chromium was found") {
        eprintln!("skipped: no Chrome or Chromium on this computer");
        return Ok(());
    }
    assert!(
        said.contains("button Knock") || said.contains("button \\\"Knock\\\""),
        "{said}"
    );
    assert_eq!(profiles(id)?, 1);
    drop(input);
    assert!(ez.wait()?.success());
    assert_eq!(profiles(id)?, 0);
    Ok(())
}
