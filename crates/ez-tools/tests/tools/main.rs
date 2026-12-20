//! Each tool's behaviour through its public API, on temporary directories.

mod edit;
mod git;
mod read;
mod search;
#[cfg(unix)]
mod shell;
mod support;
mod web;
mod write;
