//! Starts a command in Windows PowerShell. The Windows half of `command_run`.

use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::command_run::{AI_AGENT, Job};
use crate::exit::Exit;
use crate::terminal_text::TerminalText;
use crate::win_tree::kill_tree;

/// Gives the command a console nobody sees. What it changes there, such as the encoding, stays out of the
/// user's terminal, and no window opens when `ez` itself has no console.
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// How long an ended process tree has to be gone.
const KILL_GRACE: Duration = Duration::from_secs(5);

/// One run of a command: what it printed, and how it ended. Dropping it ends the command.
pub(crate) struct Session {
    stop: CancellationToken,
    pub(crate) output: Arc<Mutex<TerminalText>>,
    pub(crate) reader: oneshot::Receiver<()>,
    pub(crate) status: oneshot::Receiver<Exit>,
}

impl Session {
    /// Starts the command, and starts reading what it prints.
    pub(crate) async fn start(job: Job<'_>) -> Result<Self, String> {
        if job.fence.is_some() {
            return Err("there is no sandbox on this system".to_owned());
        }
        let mut child = Command::new("powershell.exe")
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
            .arg(script(job.command))
            .current_dir(job.cwd)
            .env_clear()
            .envs(job.env.for_command())
            .env("AI_AGENT", AI_AGENT)
            .env("TERM", "dumb")
            .env("PAGER", "cat")
            .env("GIT_PAGER", "cat")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| format!("cannot start PowerShell: {error}"))?;
        let output = Arc::new(Mutex::new(TerminalText::new()));
        let (read, reader) = oneshot::channel();
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let kept = Arc::clone(&output);
        tokio::spawn(async move {
            tokio::join!(read_pipe(out, &kept), read_pipe(err, &kept));
            let _ = read.send(());
        });
        let stop = CancellationToken::new();
        let (done, status) = oneshot::channel();
        let stopped = stop.clone();
        tokio::spawn(async move {
            let _ = done.send(watch(child, stopped).await);
        });
        Ok(Self {
            stop,
            output,
            reader,
            status,
        })
    }

    /// Ends the command with everything it started.
    pub(crate) async fn end(&mut self) {
        self.stop.cancel();
        let _ = tokio::time::timeout(KILL_GRACE, &mut self.status).await;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

/// Waits for the command, and ends its process tree when it is told to stop first.
async fn watch(mut child: Child, stop: CancellationToken) -> Exit {
    let status = tokio::select! {
        biased;
        status = child.wait() => status,
        () = stop.cancelled() => {
            // The child is not waited for yet, so its id still belongs to it.
            kill_tree(child.id()).await;
            let _ = child.start_kill();
            child.wait().await
        }
    };
    status
        .ok()
        .and_then(|status| status.code())
        .map_or(Exit::Unknown, Exit::Code)
}

async fn read_pipe(pipe: Option<impl AsyncRead + Unpin>, output: &Mutex<TerminalText>) {
    let Some(mut pipe) = pipe else {
        return;
    };
    let mut buffer = [0u8; 8192];
    while let Ok(read) = pipe.read(&mut buffer).await {
        if read == 0 {
            return;
        }
        output
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(&buffer[..read]);
    }
}

/// The command as a script that prints UTF-8 and ends with the exit code of the program that failed.
///
/// By itself PowerShell prints in the code page of the system, which has no room for most letters, and
/// turns every exit code into 1. It also reads files in that code page and has `>` write UTF-16, which
/// other programs take for a binary file. The command is a script block of its own, so `param` works and errors
/// name the right line. A program that only wrote to the error stream did not fail.
pub(crate) fn script(command: &str) -> String {
    let mut quoted = String::with_capacity(command.len());
    for letter in command.chars() {
        // PowerShell takes each of these for a single quote, and two of them for the letter itself.
        if matches!(letter, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            quoted.push(letter);
        }
        quoted.push(letter);
    }
    format!(
        "[Console]::OutputEncoding=$OutputEncoding=[Text.UTF8Encoding]::new($false);\
         $PSDefaultParameterValues=@{{'Out-File:Encoding'='utf8';'Get-Content:Encoding'='utf8'}};\
         . ([scriptblock]::Create('{quoted}\n$ezOk=$?'));\
         if(-not $ezOk){{if($LASTEXITCODE){{exit $LASTEXITCODE}};\
         if($Error.Count -and $Error[0].FullyQualifiedErrorId -like 'NativeCommandError*'){{exit 0}};exit 1}}"
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use ez_protocol::Environment;
    use tokio_util::sync::CancellationToken;

    use crate::command_run::{Job, run};

    async fn said(command: &str, seconds: u64, cancel: &CancellationToken) -> Result<String, String> {
        let env = Environment::current();
        let job = Job {
            cwd: Path::new("."),
            command,
            env: &env,
            fence: None,
            sites: None,
        };
        run(job, Duration::from_secs(seconds), cancel).await
    }

    async fn printed(command: &str) -> Result<String, String> {
        let text = said(command, 60, &CancellationToken::new()).await?;
        Ok(text.replace("\r\n", "\n").trim_end().to_owned())
    }

    #[tokio::test]
    async fn letters_of_every_script_arrive_whole() {
        let said = printed("Write-Output 'héllo → 日本'; Write-Output “it’s”").await;
        assert_eq!(said, Ok("héllo → 日本\nit’s".to_owned()));
    }

    #[tokio::test]
    async fn files_are_read_and_written_as_utf_8() -> std::io::Result<()> {
        let file = std::env::temp_dir().join(format!("ez-utf8-{}.txt", std::process::id()));
        std::fs::write(&file, "héllo → 日本\n")?;
        let path = file.display();
        let said = printed(&format!("Get-Content '{path}'; echo 'é' > '{path}'")).await;
        let written = std::fs::read_to_string(&file);
        std::fs::remove_file(&file)?;
        assert_eq!(said, Ok("héllo → 日本".to_owned()));
        assert_eq!(written?.trim_start_matches('\u{feff}'), "é\r\n");
        Ok(())
    }

    #[tokio::test]
    async fn a_failure_names_the_code_of_the_program() {
        assert_eq!(printed("cmd /c exit 7").await, Ok("[exit code 7]".to_owned()));
        assert_eq!(printed("echo oops; exit 3").await, Ok("oops\n[exit code 3]".to_owned()));
        assert!(
            printed("Get-Item no-such-file")
                .await
                .is_ok_and(|text| text.ends_with("[exit code 1]"))
        );
    }

    #[tokio::test]
    async fn a_program_that_worked_has_no_exit_code() {
        assert_eq!(printed("cmd /c exit 7; echo fine").await, Ok("fine".to_owned()));
        let warned = printed("cmd /c 'echo careful>&2' 2>&1").await;
        assert!(
            warned
                .as_ref()
                .is_ok_and(|text| text.contains("careful") && !text.contains("[exit code")),
            "{warned:?}"
        );
    }

    #[tokio::test]
    async fn long_output_is_trimmed_for_the_model() {
        let said = printed("(1..3000) -join \"`n\"").await;
        assert!(
            said.as_ref()
                .is_ok_and(|text| text.contains("[output truncated: ") && text.ends_with("3000")),
            "{said:?}"
        );
    }

    #[tokio::test]
    async fn a_command_out_of_time_ends_with_what_it_started() {
        let started =
            "$p=Start-Process ping '-n 60 127.0.0.1' -NoNewWindow -PassThru; echo \"id $($p.Id)\"; $p.WaitForExit()";
        let said = said(started, 8, &CancellationToken::new()).await;
        let text = said.err().unwrap_or_default();
        assert!(text.contains("timed out after 8s"), "{text}");
        let id = text
            .lines()
            .find_map(|line| line.strip_prefix("id "))
            .unwrap_or_default()
            .trim();
        assert!(!id.is_empty(), "{text}");
        let left = printed(&format!(
            "Get-Process -Id {id} -ErrorAction SilentlyContinue | % Id; exit 0"
        ))
        .await;
        assert_eq!(left, Ok(String::new()));
    }

    #[tokio::test]
    async fn a_cancelled_command_ends_at_once() {
        let cancel = CancellationToken::new();
        let since = Instant::now();
        let (said, ()) = tokio::join!(said("Start-Sleep -Seconds 60", 60, &cancel), async { cancel.cancel() });
        assert_eq!(said, Err("the call was cancelled".to_owned()));
        assert!(since.elapsed() < Duration::from_secs(30));
    }
}
