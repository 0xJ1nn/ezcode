//! Keeps a command's process group together, and ends it with everything it started.

use rustix::io::retry_on_intr;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, WaitOptions, kill_process_group, waitid, waitpid};
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::oneshot;

/// How long the group has to end after SIGTERM before SIGKILL.
pub(crate) const KILL_GRACE: Duration = Duration::from_secs(2);

/// The process group a command runs in, killed when the call ends before the command does.
pub(crate) struct Group {
    leader: Pid,
    ended: Arc<Mutex<bool>>,
}

impl Group {
    /// Watches the group whose head has `leader` as its process id.
    pub(crate) fn new(leader: Pid) -> Self {
        Self {
            leader,
            ended: Arc::new(Mutex::new(false)),
        }
    }

    /// Sends a signal to the whole group, unless it has ended already.
    pub(crate) fn signal(&self, signal: Signal) {
        // Held across the kill, so the leader cannot be reaped and its id reused in between.
        let ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
        if !*ended {
            let _ = kill_process_group(self.leader, signal);
        }
    }

    /// Watches for the leader to exit, ends what is left of its group, and reaps it.
    pub(crate) fn watch(&self) -> oneshot::Receiver<Exit> {
        let (done, finished) = oneshot::channel();
        let leader = self.leader;
        let ended = Arc::clone(&self.ended);
        std::thread::spawn(move || {
            let exit = reap(leader, &ended);
            let _ = done.send(exit);
        });
        finished
    }

    /// Lets what is left of the group run on.
    pub(crate) fn release(&self) {
        *self.ended.lock().unwrap_or_else(PoisonError::into_inner) = true;
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.signal(Signal::KILL);
    }
}

/// Ends when the leader has exited, and leaves it to be reaped.
pub(crate) fn exited(leader: Pid) -> oneshot::Receiver<()> {
    let (done, finished) = oneshot::channel();
    std::thread::spawn(move || {
        wait_unreaped(leader);
        let _ = done.send(());
    });
    finished
}

fn wait_unreaped(leader: Pid) {
    let _ = retry_on_intr(|| waitid(WaitId::Pid(leader), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT));
}

/// Waits for the leader to exit, kills what is left of its group, and reaps it.
fn reap(leader: Pid, ended: &Mutex<bool>) -> Exit {
    // Waiting without reaping keeps the leader's id taken, so the group kill
    // cannot reach a process that was given that id once it is free.
    wait_unreaped(leader);
    let mut ended = ended.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = kill_process_group(leader, Signal::KILL);
    let status = retry_on_intr(|| waitpid(Some(leader), WaitOptions::empty()));
    *ended = true;
    drop(ended);
    match status {
        Ok(Some((_, status))) if status.exited() => Exit::Code(status.exit_status().unwrap_or(-1)),
        Ok(Some((_, status))) if status.signaled() => Exit::Signal(status.terminating_signal().unwrap_or(0)),
        _ => Exit::Unknown,
    }
}

/// Asks the group to end, and kills it if it is still there after two seconds.
pub(crate) async fn terminate<F: Future + Unpin>(group: &Group, status: &mut F) {
    group.signal(Signal::TERM);
    if tokio::time::timeout(KILL_GRACE, &mut *status).await.is_ok() {
        return;
    }
    group.signal(Signal::KILL);
    let _ = tokio::time::timeout(KILL_GRACE, &mut *status).await;
}

/// How the command ended.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Exit {
    /// It exited by itself with this code.
    Code(i32),
    /// A signal ended it.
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
            Exit::Signal(number) => Some(format!("[{}]", signal_name(number))),
            Exit::Unknown => Some("[exit status unknown]".to_owned()),
        }
    }
}

/// The name of a signal, such as `SIGTERM`, or its number when it has no name.
fn signal_name(number: i32) -> String {
    let Some(named) = Signal::from_named_raw(number) else {
        return format!("signal {number}");
    };
    // Rustix prints a signal as `"Signal::TERM"`, quotes included.
    let name = format!("{named:?}");
    format!("SIG{}", name.trim_matches('"').trim_start_matches("Signal::"))
}
