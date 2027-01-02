//! Writing to the terminal without panicking when the reader has gone away.

use std::io::{self, Write};

use anyhow::Error;

/// Writes one line of text to stdout.
pub(crate) fn line(text: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{text}")?;
    out.flush()
}

/// Writes text to stdout without adding a newline.
pub(crate) fn text(text: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()
}

/// Flushes stdout, such as before reading an answer from the user.
pub(crate) fn flush() -> io::Result<()> {
    io::stdout().lock().flush()
}

/// Writes one line to stderr, ignoring a closed or broken error stream too.
pub(crate) fn error_line(text: &str) {
    let mut err = io::stderr().lock();
    let _ = err.write_all(text.as_bytes());
    let _ = err.write_all(b"\n");
    let _ = err.flush();
}

/// Whether an error came from a reader that closed its end of a pipe. A network error can have the same cause
/// deeper down, and is one to report.
pub(crate) fn is_broken_pipe(error: &Error) -> bool {
    error
        .downcast_ref::<io::Error>()
        .is_some_and(|io| io.kind() == io::ErrorKind::BrokenPipe)
}

/// The general `ez --help` text.
pub(crate) const HELP_GENERAL: &str = "ez — open-source AI coding CLI built in Rust\n\nUsage:\n  ez [options]                        Open the full-screen terminal UI\n  ez -p [options] [--] [prompt...]    Run one turn headlessly and print text\n  ez --print -p <TEXT> ...            Run one turn headlessly and print the reply (also --headless)\n  ez --json [options] [--] [prompt...]\n                                      Run one turn headlessly and stream JSONL events\n  ez usage --json [--days <N>]        Print local token usage for the last N days (default 7)\n  ez doctor                           Check terminal, config, keychain, and tools\n  ez setup                            Open setup\n  ez login <provider> [--print-url]   Sign in to a model provider (for example openai or google)\n  ez logout <provider>                Remove saved credentials for a model provider\n  ez import [--dry-run] [--yes]       Import slash commands of other coding tools, or list them\n  ez update                           Install the newest release\n  ez mcp [allow|forget <name>]        List MCP servers, say yes to one, or take that back\n  ez hooks [allow|forget]             List hooks, say yes to those of a project, or take that back\n  ez skills [add|update|remove]       List skills, or install, update and delete those of repositories\n  ez browser                          Let a model use the browser of this computer, as an MCP server\n  ez acp                              Work in an editor, which starts this itself\n  ez server [stop|run]                 Show the background server's status, stop it, or start it\n  ez pair [list|revoke <id>]          Start opt-in phone pairing, list paired devices, or revoke one\n  ez schema                           Print the config.jsonc JSON Schema\n\n  A prompt is the positional words joined by spaces, the value of -p/--prompt,\n  or standard input when no words are given and standard input is not a\n  terminal, or when -p - is passed. Use -- before a prompt that starts with a\n  hyphen. Value options also accept --option=value.\n\nOptions:\n  -C, --cwd <PATH>                    Run in PATH instead of the current folder\n  -p, --prompt <TEXT>                 Prompt to run; '-' reads standard input (implies --print)\n  --print, --headless                 Run one headless turn and print the reply as text\n  --json                              Stream one headless turn as JSONL events\n  --auto-approve, --yolo              Opt-in: approve trusted tool actions without asking in headless mode\n  -c, --continue                      Continue the most recent session for this folder\n  -m, --model <provider/id|id>        Override model; a bare id keeps the configured provider\n  --base-url <url>                    Address for this run's model provider\n  --key-env <NAME>                    Environment variable that holds this run's key\n  --mode <plan|ask|build|auto|bypass> Override permission mode\n  --effort <off|low|medium|high|xhigh|max>\n                                      How hard the model thinks (medium unless changed)\n  --look <void|paper|mono|term16>     Override colour look\n  --motion <full|calm|off>            Override loader motion\n  -i, --interactive <TEXT>            Open the app and send this message\n  -r, --resume <session-id>           Resume an earlier session\n  --no-session                        Do not save this headless session\n  --no-agents-md                      Do not load AGENTS.md instructions\n  --no-mouse                          Disable terminal mouse capture\n  -y, --yes                           Allow trusted actions once in headless mode, import, mcp allow, hooks allow and skills\n  -V, --version                       Print version\n  -h, --help                          Print this help\n";

/// Help for `ez acp`.
pub(crate) const HELP_ACP: &str = "Usage:\n  ez acp\n\nWork in an editor that speaks the Agent Client Protocol, such as Zed. The editor starts this\ncommand itself; its settings name it.\n";

/// Help for `ez doctor`.
pub(crate) const HELP_DOCTOR: &str =
    "Usage:\n  ez doctor\n\nCheck terminal, config, keychain, git, and provider keys. Exits 1 if any row fails.\n";
/// Help for `ez setup`.
pub(crate) const HELP_SETUP: &str = "Usage:\n  ez setup [options]\n\nOpen the guided setup screen at its first step. The steps are Look, Model, Permissions and Start. Needs a terminal.\n";
/// Help for `ez import`.
pub(crate) const HELP_IMPORT: &str = "Usage:\n  ez import [--dry-run] [--yes]\n\nBring slash commands from Claude Code, Codex, opencode and Cursor over as ez skills.\n--dry-run lists them without writing; --yes imports without asking.\n";
/// Help for `ez update`.
pub(crate) const HELP_UPDATE: &str =
    "Usage:\n  ez update\n\nInstall the newest release in place of the running program.\n";
/// Help for `ez server`.
pub(crate) const HELP_SERVER: &str =
    "Usage:\n  ez server [stop|run]\n\nShow the background server's status, stop it, or run it in the foreground.\n";
/// Help for `ez pair`.
pub(crate) const HELP_PAIR: &str = "Usage:\n  ez pair [--bind <addr:port>] [--host <host>]\n  ez pair list\n  ez pair revoke <device-id>\n\nPair a mobile device with the background server over its opt-in WebSocket listener (/v1/mobile/ws).\nThe listener is off by default and starts only when `ez pair` is run.\n--bind sets the local TCP address to listen on (default 127.0.0.1:0).\n--host sets the hostname or IP written into the ezcode://pair URI.\nlist shows paired devices stored in your keychain; revoke drops any live socket and deletes the device token.\n";
/// Help for `ez hooks`.
pub(crate) const HELP_HOOKS: &str = "Usage:\n  ez hooks\n  ez hooks allow [--yes]\n  ez hooks forget\n\nList the hooks of your config and of this project's .ez/config.jsonc: commands that run when a session\nstarts, before and after a tool, and before a turn ends.\nallow shows what this project's hooks run, then asks for your yes; --yes does not ask.\nHooks of a project run only after that yes, and are asked about again when they change.\nforget takes your yes back.\n";
/// Help for `ez browser`.
pub(crate) const HELP_BROWSER: &str = "Usage:\n  ez browser [--browser <PROGRAM>] [--time <SECONDS>] [--files]\n\nLet a model use the Chrome or Chromium of this computer. This is an MCP server: name it in your config,\nand ez starts it when it is needed.\n\n  \"mcp\": { \"browser\": { \"command\": \"ez\", \"args\": [\"browser\"] } }\n\nThe browser runs without a window and with an empty profile, which is deleted at the end.\n--browser names the program; without it the usual places are tried.\n--time is how long a page may give no sign of life (30 unless changed, 0 waits for ever).\n--files lets it open pages from the disk, which can show any file you can read.\n";
/// Help for `ez skills`.
pub(crate) const HELP_SKILLS: &str = "Usage:\n  ez skills\n  ez skills add <address> [name…] [--yes]\n  ez skills update [name…] [--yes]\n  ez skills remove <name…> [--yes]\n\nList your skills and commands, and install skills from git repositories.\n<address> is owner/repo for GitHub, or anything git takes. Put #branch, #tag or #commit after it to pick one.\nadd without a name lists what the repository has. Before anything is installed you see its files.\nupdate shows the difference and asks; remove deletes a skill that was installed. --yes does not ask.\n";
/// Help for `ez mcp`.
pub(crate) const HELP_MCP: &str = "Usage:\n  ez mcp\n  ez mcp allow <name> [--yes]\n  ez mcp forget <name>\n  ez mcp login <name> [--no-browser] [--yes]\n  ez mcp logout <name>\n\nList the MCP servers of your config and of this project's .mcp.json, and what each is doing.\nallow shows how a server is reached and what tools it has, then asks for your yes; --yes does not ask.\nA server of a project starts only after that yes, and is asked about again when it or its tools change.\nforget takes your yes back.\nlogin signs you in to a server in your browser and keeps the key in your keychain; --no-browser only prints the page.\nlogout deletes that key and asks the server to end it.\n";
/// Help for `ez schema`.
pub(crate) const HELP_SCHEMA: &str = "Usage:\n  ez schema\n\nPrint the JSON Schema for config.jsonc.\n";
/// Help for `ez usage`.
pub(crate) const HELP_USAGE: &str = "Usage:\n  ez usage --json [--days <N>]\n\nPrint local token usage from the usage log as JSON, for the last N days in UTC (default 7).\n";

/// Prints what may hold text of others.
pub(crate) fn say(text: &str) -> anyhow::Result<()> {
    Ok(line(&ez_core::visible_text(text))?)
}

/// Asks a question that is answered with yes or no. Anything but yes is a no.
pub(crate) fn agrees(question: &str) -> std::io::Result<bool> {
    text(&format!("\n{} [y/N] ", ez_core::visible_text(question)))?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_that_left_is_told_apart_from_a_network_that_broke() {
        let broken = || io::Error::from(io::ErrorKind::BrokenPipe);
        assert!(is_broken_pipe(&Error::from(broken())));
        assert!(is_broken_pipe(&Error::from(broken()).context("cannot print")));
        let network = io::Error::new(io::ErrorKind::ConnectionAborted, broken());
        assert!(!is_broken_pipe(
            &Error::from(network).context("cannot reach the provider")
        ));
    }
}
