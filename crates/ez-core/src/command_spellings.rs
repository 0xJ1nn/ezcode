//! The other ways one command can be written, so a deny rule finds it behind quotes, a path or a wrapper.
//!
//! Only deny rules use this. It errs towards finding too much, which refuses; an allow rule must match what
//! is written.

use crate::command_parts::command_parts;

/// Programs and shell words that run the command written after them.
const WRAPPERS: [&str; 27] = [
    "!",
    "builtin",
    "caffeinate",
    "command",
    "coproc",
    "do",
    "doas",
    "elif",
    "else",
    "env",
    "exec",
    "if",
    "ionice",
    "nice",
    "noglob",
    "nohup",
    "setsid",
    "stdbuf",
    "sudo",
    "then",
    "time",
    "timeout",
    "until",
    "watch",
    "while",
    "xargs",
    "find",
];
/// Programs that run a script given to them as text.
const SHELLS: [&str; 6] = ["bash", "dash", "eval", "ksh", "sh", "zsh"];
/// How many commands inside commands are looked at before the rest is left alone.
const DEPTH: usize = 4;

/// Every way a rule may know the commands in this line: as written, plainly spelled, and unwrapped.
pub(crate) fn spellings(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    collect(line, DEPTH, &mut found);
    found
}

fn collect(line: &str, depth: usize, found: &mut Vec<String>) {
    let mut commands = command_parts(line);
    if commands.hides_more {
        // Quotes nest inside an expansion, so here every separator counts, quoted or not.
        let pieces = line.split([';', '&', '|', '\n', '(', ')', '`']);
        commands.parts.extend(pieces.map(|piece| piece.trim().to_owned()));
    }
    for part in commands.parts {
        let words = words(&part);
        found.push(part);
        let first = words
            .iter()
            .position(|word| !is_assignment(word))
            .unwrap_or(words.len());
        unwrap(&words[first..], depth, found);
    }
}

/// Adds the plain spelling of a command, and of every command it could be running for its caller.
fn unwrap(words: &[String], depth: usize, found: &mut Vec<String>) {
    let Some((program, rest)) = words.split_first() else {
        return;
    };
    let program = name(program);
    found.push(
        std::iter::once(program)
            .chain(rest.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" "),
    );
    if depth == 0 {
        return;
    }
    // A redirect may stand in front of the command it belongs to.
    if WRAPPERS.contains(&program) || program.starts_with(['<', '>']) {
        // Which words are options of the wrapper is not known, so the command may start at any of them.
        for start in 0..rest.len() {
            unwrap(&rest[start..], 0, found);
            if SHELLS.contains(&name(&rest[start])) {
                scripts(&rest[start + 1..], depth, found);
            }
        }
    }
    if SHELLS.contains(&program) {
        scripts(rest, depth, found);
    }
}

fn scripts(words: &[String], depth: usize, found: &mut Vec<String>) {
    for word in words {
        collect(word, depth - 1, found);
    }
}

/// The program a word names, without its folder or the `=` zsh takes in front.
fn name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word).trim_start_matches('=')
}

/// True for `NAME=value`, which sets a variable for the command after it.
fn is_assignment(word: &str) -> bool {
    word.split_once('=')
        .is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_'))
}

/// The words of one command with their quotes and backslashes taken off.
fn words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = command.chars();
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (None, ch) if ch.is_whitespace() => words.extend(word.take()),
            (None, '\'' | '"') => {
                quote = Some(ch);
                word.get_or_insert_default();
            }
            (Some(open), ch) if open == ch => quote = None,
            (None | Some('"'), '\\') => word
                .get_or_insert_default()
                .extend(chars.next().filter(|ch| *ch != '\n')),
            (_, ch) => word.get_or_insert_default().push(ch),
        }
    }
    words.extend(word);
    words
}

#[cfg(test)]
mod tests {
    use super::{spellings, words};

    #[test]
    fn words_lose_their_quotes() {
        assert_eq!(words(r#"r\m -"rf" 'a b'  c"#), ["rm", "-rf", "a b", "c"]);
        assert_eq!(words("a ''"), ["a", ""]);
    }

    #[test]
    fn a_script_inside_a_script_is_read() {
        let found = spellings(r#"sudo -u me /bin/bash -c "env A=1 sh -c 'ls; id'""#);
        assert!(found.iter().any(|command| command == "id"), "{found:?}");
    }
}
