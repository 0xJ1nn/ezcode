//! Stands in for `ez` in the tests of the sandbox on Linux, and tries a way out that no usual program offers.

fn main() -> std::process::ExitCode {
    #[cfg(target_os = "linux")]
    {
        if let Some(code) = ez_sandbox::run_fence(std::env::args_os()) {
            return std::process::ExitCode::from(u8::try_from(code).unwrap_or(1));
        }
        // Talks to a program that listens on a socket file.
        if let Some(socket) = std::env::args_os().nth(1)
            && let Err(error) = std::os::unix::net::UnixStream::connect(socket)
        {
            eprintln!("{error}");
            return std::process::ExitCode::FAILURE;
        }
    }
    std::process::ExitCode::SUCCESS
}
