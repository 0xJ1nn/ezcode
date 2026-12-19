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

/// One external command, run by `check` or by `setup`.
struct Step {
    name: &'static str,
    program: &'static str,
    args: &'static [&'static str],
}

/// The gates `check` runs, in order; the first failure stops the run.
const GATES: &[Step] = &[
    Step {
        name: "cargo fmt",
        program: "cargo",
        args: &["fmt", "--all", "--check"],
    },
    Step {
        name: "cargo clippy",
        program: "cargo",
        args: &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
    },
    Step {
        name: "cargo xtask layers",
        program: "cargo",
        args: &["xtask", "layers"],
    },
    Step {
        name: "cargo test",
        program: "cargo",
        args: &["test", "--workspace"],
    },
    Step {
        name: "cargo deny",
        program: "cargo",
        args: &["deny", "check"],
    },
    Step {
        name: "cargo machete",
        program: "cargo",
        args: &["machete"],
    },
    Step {
        name: "check-repo",
        program: "node",
        args: &["scripts/check-repo.mjs"],
    },
];

/// What `setup` installs, in order, so a machine can run every gate.
const SETUP: &[Step] = &[
    Step {
        name: "rustup component add rustfmt clippy",
        program: "rustup",
        args: &["component", "add", "rustfmt", "clippy"],
    },
    Step {
        name: "cargo install cargo-deny cargo-machete",
        program: "cargo",
        args: &["install", "--locked", "cargo-deny", "cargo-machete"],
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

/// Runs one command, returning false when it failed or could not start.
fn run(step: &Step) -> bool {
    // Cargo sets CARGO_PKG_NAME for the children of `cargo run`, and cargo-machete then reads its
    // own subcommand name as a path, so the gate removes it and `cargo machete` behaves as typed.
    let mut command = Command::new(step.program);
    command.args(step.args).env_remove("CARGO_PKG_NAME");
    match command.status() {
        Ok(status) => status.success(),
        Err(error) => {
            eprintln!("{}: could not start {}: {error}", step.name, step.program);
            false
        }
    }
}

/// Runs each gate in turn, stopping at the first that fails.
fn check() -> ExitCode {
    for gate in GATES {
        println!("== {}", gate.name);
        if !run(gate) {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// Installs the Rust components and the tools the gates need.
fn setup() -> ExitCode {
    for step in SETUP {
        println!("== {}", step.name);
        if !run(step) {
            return ExitCode::FAILURE;
        }
    }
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
