//! The repository's task runner: one command for the gates a change must pass.

mod layers;

use std::env;
use std::process::{Command, ExitCode};

/// A subcommand `cargo xtask` accepts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    Check,
    Layers,
    Setup,
}

/// One gate of `check`, run as an external command.
struct Gate {
    name: &'static str,
    program: &'static str,
    args: &'static [&'static str],
}

/// The gates `check` runs, in order; the first failure stops the run.
const GATES: &[Gate] = &[
    Gate {
        name: "cargo fmt",
        program: "cargo",
        args: &["fmt", "--all", "--check"],
    },
    Gate {
        name: "cargo clippy",
        program: "cargo",
        args: &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
    },
    Gate {
        name: "cargo xtask layers",
        program: "cargo",
        args: &["xtask", "layers"],
    },
    Gate {
        name: "cargo test",
        program: "cargo",
        args: &["test", "--workspace"],
    },
    Gate {
        name: "check-repo",
        program: "node",
        args: &["scripts/check-repo.mjs"],
    },
];

fn main() -> ExitCode {
    match parse(env::args().nth(1).as_deref()) {
        Ok(Action::Check) => check(),
        Ok(Action::Layers) => layers::run(),
        Ok(Action::Setup) => setup(),
        Err(()) => {
            eprintln!("usage: cargo xtask check | layers | setup");
            ExitCode::FAILURE
        }
    }
}

/// Reads the subcommand, refusing anything but the three this crate knows.
fn parse(command: Option<&str>) -> Result<Action, ()> {
    match command {
        Some("check") => Ok(Action::Check),
        Some("layers") => Ok(Action::Layers),
        Some("setup") => Ok(Action::Setup),
        _ => Err(()),
    }
}

/// Runs each gate in turn, stopping at the first that fails.
fn check() -> ExitCode {
    for gate in GATES {
        println!("== {}", gate.name);
        match Command::new(gate.program).args(gate.args).status() {
            Ok(status) if status.success() => {}
            Ok(_) => return ExitCode::FAILURE,
            Err(error) => {
                eprintln!("{}: could not start {}: {error}", gate.name, gate.program);
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

/// Adds the Rust components the gates use and names the tools later gates need.
fn setup() -> ExitCode {
    println!("== rustup component add rustfmt clippy");
    match Command::new("rustup")
        .args(["component", "add", "rustfmt", "clippy"])
        .status()
    {
        Ok(status) if status.success() => {}
        Ok(_) => return ExitCode::FAILURE,
        Err(error) => {
            eprintln!("rustup: could not start it: {error}");
            return ExitCode::FAILURE;
        }
    }
    println!("Later gates also need cargo-deny and cargo-machete: cargo install --locked cargo-deny cargo-machete");
    println!("The git hooks also need lefthook.");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::{Action, parse};

    #[test]
    fn reads_the_check_command() {
        assert_eq!(parse(Some("check")), Ok(Action::Check));
    }

    #[test]
    fn reads_the_layers_command() {
        assert_eq!(parse(Some("layers")), Ok(Action::Layers));
    }

    #[test]
    fn reads_the_setup_command() {
        assert_eq!(parse(Some("setup")), Ok(Action::Setup));
    }

    #[test]
    fn refuses_an_unknown_command() {
        assert_eq!(parse(Some("publish")), Err(()));
        assert_eq!(parse(None), Err(()));
    }
}
