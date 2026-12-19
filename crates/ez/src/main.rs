//! The ezCODE command: its arguments, the terminal UI, print mode and JSON mode.

use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments == ["--version"] {
        println!("ez {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    eprintln!("ez: not built yet");
    ExitCode::from(2)
}
