//! The fence on Linux: `bwrap` for the disk and the network, and a filter for calls to the kernel.
//!
//! A fenced command is started through `ez` itself, twice. Outside, it works out the mounts, leads the network on
//! and clears up at the end. Inside, it is the first process: it starts the command behind the filter, leads the
//! network out, and ends everything with the command. It has no filter itself, so it is closed to the command.

use std::ffi::OsString;
use std::io::{self, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::os::unix::net::UnixListener;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::OnceLock;

use crate::mounts::{self, own_folder};
use crate::places::own_cache;
use crate::{Fence, Fenced, bridge, filter, kernel};

/// The first argument that makes `ez` a part of the sandbox.
const WORD: &str = "fence";
/// What a shell reports when it cannot start a command.
const NOT_STARTED: i32 = 126;
/// Where systems put it. Not looked up in `PATH`, which a project can change.
const BWRAP: [&str; 3] = [
    "/usr/bin/bwrap",
    "/usr/local/bin/bwrap",
    "/run/current-system/sw/bin/bwrap",
];

/// What runs in the sandbox, which decides how the project is mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// It ends soon, and may add files at the top of the project.
    Command,
    /// It runs beside the user's own work.
    Server,
}

impl Part {
    /// The second argument for `ez`.
    const fn word(self) -> &'static str {
        match self {
            Self::Command => "outside",
            Self::Server => "server",
        }
    }
}

static HELPER: OnceLock<PathBuf> = OnceLock::new();

/// Names the program that calls [`run_fence`] when it starts, for programs that are not `ez`.
pub fn set_helper(program: PathBuf) {
    let _ = HELPER.set(program);
}

/// Kept from the first time on: after an update the running program has no path any more, and the new one does the
/// same.
fn helper() -> Option<&'static PathBuf> {
    if HELPER.get().is_none() {
        let _ = HELPER.set(std::env::current_exe().ok()?);
    }
    HELPER.get()
}

fn bwrap() -> Option<&'static str> {
    BWRAP.into_iter().find(|program| Path::new(program).exists())
}

/// Environment marker that stops a non-`ez` executable from recursing during the availability probe.
const PROBE_GUARD: &str = "EZ_SANDBOX_PROBE";

/// Many systems have `bwrap` and do not let it work, so a command is run and has to answer.
pub(crate) fn works() -> bool {
    if std::env::var_os(PROBE_GUARD).is_some() {
        return false;
    }
    let Some(home) = std::env::home_dir().filter(|_| bwrap().is_some()) else {
        return false;
    };
    let Some(root) = own_cache(&home)
        .and_then(|cache| own_folder(&cache).ok())
        .map(|own| own.join("try"))
    else {
        return false;
    };
    let fence = Fence {
        root,
        home,
        readable: Vec::new(),
        temporary: Vec::new(),
        secrets: Vec::new(),
        copies: Vec::new(),
        allowed: Vec::new(),
        denied: Vec::new(),
        proxy: None,
    };
    if std::fs::create_dir_all(&fence.root).is_err() {
        return false;
    }
    let Some(fenced) = wrap(
        &fence,
        Part::Command,
        "/bin/sh",
        &["-c".to_owned(), "echo fenced".to_owned()],
    ) else {
        return false;
    };
    let tried = Command::new(fenced.program)
        .args(fenced.args)
        .env(PROBE_GUARD, "1")
        .stdin(Stdio::null())
        .output();
    tried.is_ok_and(|output| output.status.success() && output.stdout == b"fenced\n")
}

pub(crate) fn wrap(fence: &Fence, part: Part, program: &str, args: &[String]) -> Option<Fenced> {
    let text = |path: &Path| path.display().to_string();
    let mut all = vec![WORD.to_owned(), part.word().to_owned()];
    let mut say = |name: &str, value: String| all.extend([name.to_owned(), value]);
    say("root", text(&fence.root));
    say("home", text(&fence.home));
    // Worked out here: inside, the variables name other folders.
    say("cache", text(&own_cache(&fence.home)?));
    for (name, places) in [("readable", &fence.readable), ("temporary", &fence.temporary)] {
        places.iter().for_each(|place| say(name, text(place)));
    }
    let lists = [
        ("secret", &fence.secrets),
        ("copy", &fence.copies),
        ("allowed", &fence.allowed),
        ("denied", &fence.denied),
    ];
    for (name, list) in lists {
        list.iter().for_each(|value| say(name, value.clone()));
    }
    if let Some(port) = fence.proxy {
        say("proxy", port.to_string());
    }
    all.extend(["--".to_owned(), program.to_owned()]);
    all.extend(args.iter().cloned());
    Some(Fenced {
        program: text(helper()?),
        args: all,
        env: Vec::new(),
    })
}

/// Does this program's part of the sandbox when it was started for that, and gives back its exit code. Call it
/// first of all: `None` means that this is an ordinary start.
pub fn run_fence(args: impl IntoIterator<Item = OsString>) -> Option<i32> {
    let mut args = args.into_iter().skip(1);
    if args.next()? != WORD {
        return None;
    }
    let part = args.next()?;
    let args: Vec<OsString> = args.collect();
    let done = match part.to_str()? {
        "outside" => outside(Part::Command, args),
        "server" => outside(Part::Server, args),
        "inside" => inside(&args),
        _ => return None,
    };
    Some(done.unwrap_or_else(|error| {
        let _ = writeln!(io::stderr(), "ez: the sandbox did not start the command: {error}");
        NOT_STARTED
    }))
}

fn outside(part: Part, args: Vec<OsString>) -> io::Result<i32> {
    let (fence, cache, command) = read(args)?;
    let bwrap = bwrap().ok_or_else(|| io::Error::other("bwrap is not installed"))?;
    let own = own_folder(&cache)?;
    let mounts = match part {
        Part::Command => mounts::for_command(&fence, &cache, &own)?,
        Part::Server => mounts::for_server(&fence, &cache, &own)?,
    };
    let helper = std::env::current_exe()?;
    let mut start = Command::new(bwrap);
    start.args([
        "--die-with-parent",
        "--as-pid-1",
        "--unshare-user",
        "--unshare-pid",
        "--unshare-net",
        "--unshare-ipc",
    ]);
    start
        .args(["--cap-drop", "ALL"])
        .args(&mounts.args)
        .arg("--")
        .arg(helper)
        .args([WORD, "inside"]);
    let socket = own.join(format!("{}.socket", std::process::id()));
    if let Some(port) = fence.proxy {
        // One with this name can only be left from a process that is gone.
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)?;
        std::thread::spawn(move || bridge::to_proxy(&listener, port));
        start.arg(port.to_string()).arg(&socket);
    }
    start.arg("--").args(command);
    // The whole group is told to stop. This process stays to clear up, and the sandbox until the command has ended.
    kernel::outlive_signals();
    let ended = start.status();
    let _ = std::fs::remove_file(&socket);
    drop(mounts);
    ended.map(code)
}

fn code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// Reads what [`wrap`] wrote.
fn read(args: Vec<OsString>) -> io::Result<(Fence, PathBuf, Vec<OsString>)> {
    let wrong = || io::Error::other("its description cannot be read");
    let mut fence = Fence {
        root: PathBuf::new(),
        home: PathBuf::new(),
        readable: Vec::new(),
        temporary: Vec::new(),
        secrets: Vec::new(),
        copies: Vec::new(),
        allowed: Vec::new(),
        denied: Vec::new(),
        proxy: None,
    };
    let mut cache = PathBuf::new();
    let mut args = args.into_iter();
    loop {
        let name = args.next().ok_or_else(wrong)?;
        if name == "--" {
            break;
        }
        let value = args.next().ok_or_else(wrong)?;
        let text = || value.clone().into_string().map_err(|_| wrong());
        match name.to_str() {
            Some("root") => fence.root = value.into(),
            Some("home") => fence.home = value.into(),
            Some("cache") => cache = value.into(),
            Some("readable") => fence.readable.push(value.into()),
            Some("temporary") => fence.temporary.push(value.into()),
            Some("secret") => fence.secrets.push(text()?),
            Some("copy") => fence.copies.push(text()?),
            Some("allowed") => fence.allowed.push(text()?),
            Some("denied") => fence.denied.push(text()?),
            Some("proxy") => fence.proxy = Some(text()?.parse().map_err(|_| wrong())?),
            _ => return Err(wrong()),
        }
    }
    Ok((fence, cache, args.collect()))
}

fn inside(args: &[OsString]) -> io::Result<i32> {
    // First of all: this process can open sockets the command cannot, so the command must not take it over.
    kernel::close_to_others()?;
    let wrong = || io::Error::other("its description cannot be read");
    let at = args.iter().position(|arg| arg == "--").ok_or_else(wrong)?;
    let (program, rest) = args[at + 1..].split_first().ok_or_else(wrong)?;
    match &args[..at] {
        [] => {}
        [port, socket] => {
            let port: u16 = port.to_str().and_then(|port| port.parse().ok()).ok_or_else(wrong)?;
            let (listener, socket) = (TcpListener::bind((Ipv4Addr::LOCALHOST, port))?, PathBuf::from(socket));
            std::thread::spawn(move || bridge::to_socket(&listener, &socket));
        }
        _ => return Err(wrong()),
    }
    let calls = kernel::CALLS.ok_or_else(|| io::Error::other("this processor is not supported"))?;
    let mut command = Command::new(program);
    command.args(rest);
    kernel::close_ways_out(&mut command, filter::steps(&calls));
    let child = command.spawn()?;
    kernel::wait_as_first(child.id()).map(code)
}

#[cfg(test)]
mod tests {
    /// Test name includes `outside` so libtest matches the probe arguments if recursion is unguarded.
    #[test]
    fn outside_probe_in_test_binary_returns_false_without_recursing() {
        assert!(!super::works());
    }
}
