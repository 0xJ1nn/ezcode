//! Prints the event schema, so `cargo xtask schema` can write `schema/event.json`.

use std::process::ExitCode;

fn main() -> ExitCode {
    match ez_protocol::event_schema_json() {
        Ok(json) => {
            print!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("could not render the event schema: {error}");
            ExitCode::FAILURE
        }
    }
}
