//! Choosing the prompt from a flag, positional words or standard input.

use std::io::{IsTerminal, Read};

/// What a headless run writes to stdout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OutputMode {
    Print,
    Json,
}

impl OutputMode {
    pub(super) fn missing_prompt(self) -> String {
        match self {
            Self::Print => "-p needs a prompt string (or text on standard input)".to_owned(),
            Self::Json => "--json needs a prompt (or text on standard input)".to_owned(),
        }
    }
}

/// How the prompt was asked for on the command line.
#[derive(Debug, Default)]
pub(super) struct PromptInput {
    /// Text given with `--prompt`.
    pub(super) text: Option<String>,
    /// Whether `-` asked for standard input.
    pub(super) stdin: bool,
    /// Whether `-p` was given.
    pub(super) short: bool,
    /// Whether `--print` or `--headless` was given.
    pub(super) printed: bool,
}

impl PromptInput {
    /// Resolves the prompt for a headless mode.
    pub(super) fn resolve(&self, mode: OutputMode, words: &[String]) -> Result<String, String> {
        if self.stdin {
            return read_stdin(mode);
        }
        let mut parts = Vec::new();
        if let Some(text) = &self.text {
            parts.push(text.clone());
        }
        if !words.is_empty() {
            parts.push(words.join(" "));
        }
        if !parts.is_empty() {
            let prompt = parts.join(" ");
            return (!prompt.trim().is_empty())
                .then_some(prompt)
                .ok_or_else(|| mode.missing_prompt());
        }
        read_stdin(mode)
    }
}

fn read_stdin(mode: OutputMode) -> Result<String, String> {
    if std::io::stdin().is_terminal() {
        return Err(mode.missing_prompt());
    }
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| format!("cannot read the prompt from standard input: {error}"))?;
    stdin_prompt(mode, &input)
}

fn stdin_prompt(mode: OutputMode, input: &str) -> Result<String, String> {
    let prompt = input.trim_end_matches(['\r', '\n']);
    if prompt.is_empty() {
        Err(mode.missing_prompt())
    } else {
        Ok(prompt.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{OutputMode, stdin_prompt};

    #[test]
    fn stdin_trims_only_trailing_line_ends() {
        assert_eq!(stdin_prompt(OutputMode::Print, "a\nb\r\n"), Ok("a\nb".to_owned()));
        assert_eq!(stdin_prompt(OutputMode::Json, " hi \n"), Ok(" hi ".to_owned()));
        assert!(stdin_prompt(OutputMode::Print, "\r\n").is_err());
    }
}
