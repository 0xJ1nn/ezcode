//! The repository's task runner: one command for the gates a change must pass.

mod commit_msg;
mod layers;

use std::env;
use std::process::{Command, ExitCode};

/// A subcommand `cargo xtask` accepts.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Action {
    Check,
    CommitMsg(String),
    Layers,
    Schema,
    Setup,
}

/// One external command, run by `check` or by `setup`.
struct Step {
    name: &'static str,
    program: &'static str,
    args: &'static [&'static str],
}

/// The gates `check` runs on Windows, in order; the first failure stops the run.
/// The benchmark and dependency gates use Unix hosts; the lockfile is shared with them.
#[cfg(windows)]
const GATES: &[Step] = &[
    Step {
        name: "cargo fmt",
        program: "cargo",
        args: &["fmt", "--all", "--check"],
    },
    Step {
        name: "cargo clippy",
        program: "cargo",
        args: &[
            "clippy",
            "--workspace",
            "--exclude",
            "ez-bench",
            "--all-targets",
            "--all-features",
            "--",
            "-D",
            "warnings",
        ],
    },
    Step {
        name: "cargo xtask layers",
        program: "cargo",
        args: &["xtask", "layers"],
    },
    Step {
        name: "cargo test",
        program: "cargo",
        args: &["test", "--workspace", "--exclude", "ez-bench", "--all-features"],
    },
    Step {
        name: "check-repo",
        program: "node",
        args: &["scripts/check-repo.mjs"],
    },
    Step {
        name: "cargo build --release",
        program: "cargo",
        args: &["build", "--release", "--locked", "--package", "ez"],
    },
];

/// The gates `check` runs, in order; the first failure stops the run.
#[cfg(not(windows))]
const GATES: &[Step] = &[
    Step {
        name: "cargo fmt",
        program: "cargo",
        args: &["fmt", "--all", "--check"],
    },
    Step {
        name: "cargo clippy",
        program: "cargo",
        args: &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--",
            "-D",
            "warnings",
        ],
    },
    Step {
        name: "cargo xtask layers",
        program: "cargo",
        args: &["xtask", "layers"],
    },
    Step {
        name: "cargo test",
        program: "cargo",
        args: &["test", "--workspace", "--all-features"],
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
    Step {
        name: "cargo build --release",
        program: "cargo",
        args: &["build", "--release", "--package", "ez"],
    },
    Step {
        name: "ez-bench speed",
        program: "cargo",
        args: &["run", "--release", "--package", "ez-bench", "--", "speed"],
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
    let args: Vec<String> = env::args().skip(1).collect();
    match parse(&args) {
        Ok(Action::Check) => check(),
        Ok(Action::CommitMsg(path)) => commit_msg::run(Some(&path)),
        Ok(Action::Layers) => layers::run(),
        Ok(Action::Schema) => schema(),
        Ok(Action::Setup) => setup(),
        Err(()) => {
            eprintln!("usage: cargo xtask check | layers | schema | setup | commit-msg <file>");
            ExitCode::FAILURE
        }
    }
}

/// Reads the subcommand and the file commit-msg takes, refusing anything this crate does not know.
fn parse(args: &[String]) -> Result<Action, ()> {
    match args {
        [command] if command == "check" => Ok(Action::Check),
        [command] if command == "layers" => Ok(Action::Layers),
        [command] if command == "schema" => Ok(Action::Schema),
        [command] if command == "setup" => Ok(Action::Setup),
        [command, path] if command == "commit-msg" => Ok(Action::CommitMsg(path.clone())),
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

/// Writes the schema the protocol crate generates to the file the repository keeps.
fn schema() -> ExitCode {
    const PATH: &str = "crates/ez-protocol/schema/event.json";
    // Cargo sets CARGO_PKG_NAME for everything `cargo run` starts, and tools read it as their own package.
    let output = match Command::new("cargo")
        .args(["run", "--quiet", "--package", "ez-protocol", "--example", "schema"])
        .env_remove("CARGO_PKG_NAME")
        .output()
    {
        Ok(output) => output,
        Err(error) => {
            eprintln!("schema: could not start cargo: {error}");
            return ExitCode::FAILURE;
        }
    };
    if !output.status.success() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        eprintln!("schema: the protocol crate produced no schema");
        return ExitCode::FAILURE;
    }
    match std::fs::write(PATH, &output.stdout) {
        Ok(()) => {
            println!("wrote {PATH}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("schema: could not write {PATH}: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Installs the Rust components, the tools the gates need and the git hooks.
fn setup() -> ExitCode {
    for step in SETUP {
        println!("== {}", step.name);
        if !run(step) {
            return ExitCode::FAILURE;
        }
    }
    println!("== lefthook install");
    if !install_hooks() {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Installs the git hooks, and explains how to get lefthook when the machine lacks it.
fn install_hooks() -> bool {
    match Command::new("lefthook").arg("install").status() {
        Ok(status) if status.success() => true,
        Ok(_) => {
            eprintln!("lefthook install failed");
            false
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if cfg!(windows) {
                println!(
                    "lefthook is not installed: install it from https://lefthook.dev/install/, then `cargo xtask setup` again"
                );
            } else {
                println!("lefthook is not installed: run `brew install lefthook`, then `cargo xtask setup` again");
            }
            true
        }
        Err(error) => {
            eprintln!("could not start lefthook: {error}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, parse};

    /// The arguments of a cargo xtask call, without the binary name.
    fn args(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn reads_the_check_command() {
        assert_eq!(parse(&args(&["check"])), Ok(Action::Check));
    }

    #[test]
    fn reads_the_layers_command() {
        assert_eq!(parse(&args(&["layers"])), Ok(Action::Layers));
    }

    #[test]
    fn reads_the_schema_command() {
        assert_eq!(parse(&args(&["schema"])), Ok(Action::Schema));
    }

    #[test]
    fn reads_the_setup_command() {
        assert_eq!(parse(&args(&["setup"])), Ok(Action::Setup));
    }

    #[test]
    fn reads_the_commit_msg_command_and_its_file() {
        assert_eq!(
            parse(&args(&["commit-msg", ".git/COMMIT_EDITMSG"])),
            Ok(Action::CommitMsg(".git/COMMIT_EDITMSG".to_owned()))
        );
    }

    #[test]
    fn refuses_an_unknown_command() {
        assert_eq!(parse(&args(&["publish"])), Err(()));
        assert_eq!(parse(&args(&[])), Err(()));
    }

    #[test]
    fn refuses_commit_msg_without_a_file() {
        assert_eq!(parse(&args(&["commit-msg"])), Err(()));
    }
}
