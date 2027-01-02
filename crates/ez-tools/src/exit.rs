//! How a command ended, and the line that says so.

/// How the command ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Exit {
    /// It exited by itself with this code.
    Code(i32),
    /// A signal ended it.
    #[cfg(unix)]
    Signal(i32),
    /// The wait reported nothing we understand.
    Unknown,
}

impl Exit {
    /// The line a failed command ends its output with, or nothing when it succeeded.
    pub(crate) fn note(self) -> Option<String> {
        match self {
            Exit::Code(0) => None,
            Exit::Code(code) => Some(format!("[exit code {code}]")),
            #[cfg(unix)]
            Exit::Signal(number) => Some(format!("[{}]", signal_name(number))),
            Exit::Unknown => Some("[exit status unknown]".to_owned()),
        }
    }
}

/// The name of a signal, such as `SIGTERM`, or its number when it has no name.
#[cfg(unix)]
fn signal_name(number: i32) -> String {
    let Some(named) = rustix::process::Signal::from_named_raw(number) else {
        return format!("signal {number}");
    };
    // Rustix prints a signal as `"Signal::TERM"`, quotes included.
    let name = format!("{named:?}");
    format!("SIG{}", name.trim_matches('"').trim_start_matches("Signal::"))
}
