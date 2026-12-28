//! The few calls to the kernel that the standard library has no function for.

use std::ffi::{c_int, c_ulong, c_ushort};
use std::io;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, ExitStatus};

use crate::filter::{self, Calls, Step};

/// The calls of this processor. `None` where the filter does not know them, and there is no sandbox.
#[cfg(target_arch = "aarch64")]
pub(crate) const CALLS: Option<Calls> = Some(filter::AARCH64);
#[cfg(target_arch = "x86_64")]
pub(crate) const CALLS: Option<Calls> = Some(filter::X86_64);
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
pub(crate) const CALLS: Option<Calls> = None;

const SET_DUMPABLE: c_int = 4;
const SET_SECCOMP: c_int = 22;
const SECCOMP_FILTER: c_ulong = 2;
const SET_NO_NEW_PRIVILEGES: c_int = 38;

/// Hang-up, interrupt, quit and terminate.
const STOPPING: [c_int; 4] = [1, 2, 3, 15];
const BY_DEFAULT: usize = 0;
const IGNORED: usize = 1;

/// The kernel's `sock_fprog`.
#[repr(C)]
struct Program {
    length: c_ushort,
    steps: *const Step,
}

unsafe extern "C" {
    fn prctl(option: c_int, ...) -> c_int;
    fn signal(number: c_int, handler: usize) -> usize;
    fn wait(status: *mut c_int) -> c_int;
}

/// Puts a filter on a command and all it starts, which cannot be taken off again, and lets signals stop it.
pub(crate) fn close_ways_out(command: &mut Command, steps: Vec<Step>) {
    // SAFETY: between fork and exec only `signal` and `prctl` are called, which allocate nothing. The steps were
    // made before.
    unsafe {
        command.pre_exec(move || {
            for number in STOPPING {
                signal(number, BY_DEFAULT);
            }
            apply(&steps)
        });
    }
}

fn apply(steps: &[Step]) -> io::Result<()> {
    let program = Program {
        length: c_ushort::try_from(steps.len()).unwrap_or(c_ushort::MAX),
        steps: steps.as_ptr(),
    };
    let (on, unused): (c_ulong, c_ulong) = (1, 0);
    // SAFETY: the option takes four numbers and no pointer.
    done(unsafe { prctl(SET_NO_NEW_PRIVILEGES, on, unused, unused, unused) })?;
    // SAFETY: `program` and the steps it points to have the kernel's layout and live until the call returns, by
    // which time the kernel has its own copy.
    done(unsafe { prctl(SET_SECCOMP, SECCOMP_FILTER, &raw const program, unused, unused) })
}

/// Keeps other processes of the same user from reading this one or changing what it does.
pub(crate) fn close_to_others() -> io::Result<()> {
    let unused: c_ulong = 0;
    // SAFETY: the option takes four numbers and no pointer.
    done(unsafe { prctl(SET_DUMPABLE, unused, unused, unused, unused) })
}

/// Lets this process and what it starts go on when they are told to stop.
pub(crate) fn outlive_signals() {
    for number in STOPPING {
        // SAFETY: ignoring a signal installs no handler, so no code of ours runs at a bad moment.
        unsafe { signal(number, IGNORED) };
    }
}

/// Waits for a process as the first one of a sandbox, which also has to wait for every process left alone.
pub(crate) fn wait_as_first(process: u32) -> io::Result<ExitStatus> {
    loop {
        let mut status: c_int = 0;
        // SAFETY: `status` is one writable number, which is all the call writes to.
        let ended = unsafe { wait(&raw mut status) };
        if u32::try_from(ended) == Ok(process) {
            return Ok(ExitStatus::from_raw(status));
        }
        let error = io::Error::last_os_error();
        if ended < 0 && error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn done(result: c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
