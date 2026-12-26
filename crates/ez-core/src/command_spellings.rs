//! The other ways one command can be written, so a deny rule finds it behind quotes, a path or a wrapper.
//!
//! Only deny rules use this. It errs towards finding too much, which refuses; an allow rule must match what
//! is written.

use crate::command_parts::command_parts;
use crate::command_words::{UNKNOWN, is_open, matched_words, name, words};

/// Programs and shell words that run the command written after them.
const WRAPPERS: [&str; 28] = [
    "!",
    "builtin",
    "busybox",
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
const SHELLS: [&str; 15] = [
    "ash", "bash", "dash", "eval", "fish", "flock", "ksh", "runuser", "script", "sh", "source", "su", "trap", "watch",
    "zsh",
];
/// The shell word that runs a file. As an argument it is the folder, which every other command may name.
const DOT: &str = ".";
/// The most words after a wrapper that are looked at. Every one of them may begin a command.
const MOST_WORDS: usize = 500;
/// How many commands inside commands are looked at. Deeper ones count as unknown.
const DEPTH: usize = 4;

/// Every way a rule may know the commands in this line: as written, plainly spelled, and unwrapped.
pub(crate) fn spellings(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    collect(line, DEPTH, &mut found);
    #[cfg(windows)]
    found.extend(crate::command_powershell::spellings(
        &crate::command_heredocs::without_heredocs(line),
    ));
    found
}

fn collect(line: &str, depth: usize, found: &mut Vec<String>) {
    let commands = command_parts(line);
    if commands.lost {
        found.push(UNKNOWN.to_string());
    }
    let mut parts = commands.parts;
    parts.extend(commands.inner);
    let is_script = parts.iter().any(|part| {
        let words = words(part);
        words.iter().any(|word| word == DOT || SHELLS.contains(&name(word)))
            || words.first().is_some_and(|word| is_unknown(word))
    });
    let mut written = Vec::new();
    for text in &commands.fed {
        if is_script {
            script(text, depth, found);
        } else {
            written.extend(text.lines().flat_map(|line| command_parts(&literal(line)).parts));
        }
    }
    if commands.hides_more {
        // Whatever was misread, a command that is written out is found.
        let pieces = line.split([';', '&', '|', '\n', '(', ')', '`']);
        written.extend(pieces.map(|piece| literal(piece.trim())));
    }
    for part in parts {
        let words = words(&part);
        if commands.pipes && reads_script(&words) {
            found.push(UNKNOWN.to_string());
        }
        if is_script {
            here_strings(&words, depth, found);
        }
        found.push(part.replace(UNKNOWN, "$"));
        spell(&words, depth, found);
        let matched = matched_words(&part);
        if matched != words {
            spell(&matched, depth, found);
        }
    }
    // These are text to the shell, so what looks open in them is not.
    let mut spelled = Vec::new();
    for part in written {
        spell(&words(&part), depth, &mut spelled);
        spelled.push(part);
    }
    found.extend(spelled.into_iter().filter(|command| !is_open(command)));
}

/// Adds the spellings of one command.
fn spell(words: &[String], depth: usize, found: &mut Vec<String>) {
    let goes_on = |word: &String| SHELLS.contains(&name(word)) || WRAPPERS.contains(&name(word));
    if depth == 0 && words.iter().any(goes_on) {
        found.push(UNKNOWN.to_string());
    }
    let first = words
        .iter()
        .position(|word| !is_assignment(word))
        .unwrap_or(words.len());
    unwrap(&words[first..], depth, found);
}

/// The same text for a shell that fills nothing in.
fn literal(text: &str) -> String {
    text.replace(UNKNOWN, "$").replace('$', "\\$")
}

/// Adds the plain spelling of a command, and of every command it could be running for its caller.
fn unwrap(words: &[String], depth: usize, found: &mut Vec<String>) {
    let Some((program, rest)) = words.split_first() else {
        return;
    };
    // `</dev/null` in front is no program in a folder.
    let program = if is_redirect(program) { program } else { name(program) };
    let unknown = is_unknown(program);
    // A pattern such as `gi?` runs whatever file it finds.
    let spelled = if unknown && !is_open(program) {
        UNKNOWN.to_string()
    } else {
        program.to_owned()
    };
    found.push(
        std::iter::once(spelled.as_str())
            .chain(rest.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" "),
    );
    if depth == 0 {
        return;
    }
    // A redirect may stand in front of the command it belongs to.
    if unknown || WRAPPERS.contains(&program) || is_redirect(program) {
        if rest.len() > MOST_WORDS {
            found.push(UNKNOWN.to_string());
            return;
        }
        // Which words are options of the wrapper is not known, so the command may start at any of them.
        let given = with_input(words);
        let rest = &given[1..];
        let splits = |word: &String| word.starts_with("-S") || word.starts_with("--split-string");
        let env = words.iter().position(|word| name(word) == "env");
        if env.is_some_and(|at| words[at..].iter().any(splits)) {
            found.push(UNKNOWN.to_string());
        }
        for start in 0..rest.len() {
            // What `xargs` reads comes after the command it was given.
            if given.len() > words.len() && start + 1 == rest.len() && start > 0 {
                break;
            }
            if !is_unknown(name(&rest[start])) || may_start(program, rest, start) {
                unwrap(&rest[start..], 0, found);
            }
            if SHELLS.contains(&name(&rest[start])) || (rest[start] == DOT && may_start(program, rest, start)) {
                scripts(name(&rest[start]), &rest[start + 1..], depth, found);
            }
        }
    }
    if unknown || program == DOT || SHELLS.contains(&program) {
        scripts(program, rest, depth, found);
    }
}

/// True where a wrapper's command can begin, going by the words in front. An unknown word further on is taken for
/// an argument: were it a command, `time ls $x` could run anything.
fn may_start(wrapper: &str, rest: &[String], start: usize) -> bool {
    let mut front = &rest[..start];
    if wrapper == "find" {
        let runs = |word: &String| matches!(word.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir");
        let Some(at) = front.iter().rposition(runs) else {
            return false;
        };
        front = &front[at + 1..];
    }
    let is_option = |word: &String| word.starts_with('-') || is_redirect(word);
    // `timeout 5 …` and `< file …` have a word of their own first.
    let mut own = usize::from(wrapper == "timeout" || wrapper.ends_with('<'));
    for (at, word) in front.iter().enumerate() {
        let follows_option = at > 0 && is_option(&front[at - 1]);
        if WRAPPERS.contains(&name(word)) {
            own += usize::from(name(word) == "timeout");
        } else if !is_option(word) && !is_assignment(word) && !follows_option {
            if own == 0 {
                return false;
            }
            own -= 1;
        }
    }
    true
}

fn is_redirect(word: &str) -> bool {
    word.trim_start_matches(|ch: char| ch.is_ascii_digit())
        .starts_with(['<', '>'])
}

/// True for a program only the shell can name: it holds a variable, or is a pattern for file names.
fn is_unknown(program: &str) -> bool {
    is_open(program) || (!matches!(program, "[" | "[[") && program.contains(['*', '?', '[']))
}

/// The words with what `xargs` reads put in: at the end, or where the word after `-I` stands.
fn with_input(words: &[String]) -> Vec<String> {
    let Some(xargs) = words.iter().position(|word| name(word) == "xargs") else {
        return words.to_vec();
    };
    let (mut place, mut command) = (None, xargs + 1);
    for (at, word) in words.iter().enumerate().skip(xargs + 1) {
        if let Some(own) = word.strip_prefix("-I") {
            let next = words.get(at + 1).map_or("{}", String::as_str);
            place = Some(if own.is_empty() { next } else { own });
            command = words.len().min(at + 1 + usize::from(own.is_empty()));
            break;
        }
        if word.starts_with("-i") || word.starts_with("--replace") {
            place = Some(word.split_once('=').map_or("{}", |(_, own)| own));
            command = at + 1;
            break;
        }
    }
    let unknown = UNKNOWN.to_string();
    let filled = |word: &String| match place.filter(|place| !place.is_empty()) {
        Some(place) => word.replace(place, &unknown),
        None => word.clone(),
    };
    let after = words[command..].iter().map(filled);
    let last = place.is_none().then(|| unknown.clone());
    // Its own options go, so that what is first is the command.
    let own = if place.is_some() { xargs + 1 } else { command };
    words[..own].iter().cloned().chain(after).chain(last).collect()
}

/// Reads what a shell was given to run. Without `-c` that is a file, and the words after it are only data.
fn scripts(shell: &str, words: &[String], depth: usize, found: &mut Vec<String>) {
    let mut is_text = matches!(shell, "eval" | "trap" | "watch");
    // The first word of these is a user or a file, and `-c` may still follow.
    let takes_more = matches!(shell, "flock" | "runuser" | "script" | "su");
    let mut follows_option = false;
    for word in words {
        if is_text {
            script(word, depth, found);
            continue;
        }
        let is_option = word.starts_with(['-', '+']);
        if !is_option && !follows_option && !is_open(word) && !is_redirect(word) && !takes_more {
            return;
        }
        is_text = is_open(word) || (is_option && !word.starts_with("--") && word.contains('c'));
        follows_option = is_option || word.ends_with('<');
    }
}

/// Reads the text after every `<<<`, which a shell in the same line may run.
fn here_strings(words: &[String], depth: usize, found: &mut Vec<String>) {
    for (at, word) in words.iter().enumerate() {
        let Some((_, text)) = word.split_once("<<<") else {
            continue;
        };
        let text = if text.is_empty() {
            words.get(at + 1).map_or("", String::as_str)
        } else {
            text
        };
        script(text, depth, found);
    }
}

/// True for a shell that is given no script, and so runs what is piped into it.
fn reads_script(words: &[String]) -> bool {
    let Some(first) = words.iter().position(|word| !is_assignment(word)) else {
        return false;
    };
    let shell = |word: &String| {
        matches!(
            name(word),
            "ash" | "bash" | "dash" | "fish" | "ksh" | "sh" | "source" | "zsh" | DOT
        )
    };
    let program = name(&words[first]);
    let rest = &words[first + 1..];
    let wrapped = || {
        let wraps = WRAPPERS.contains(&program) || is_redirect(program);
        (0..rest.len()).find(|start| wraps && shell(&rest[*start]) && may_start(program, rest, *start))
    };
    let given = if shell(&words[first]) {
        rest
    } else if let Some(start) = wrapped() {
        &rest[start + 1..]
    } else {
        return false;
    };
    let mut follows_option = false;
    for word in given {
        let is_option = word.starts_with(['-', '+']);
        if is_option && !word.starts_with("--") && word.contains(['c', 's']) {
            return word.contains('s') && !word.contains('c');
        }
        let is_file = !is_option && !follows_option && !is_redirect(word);
        if is_file {
            return ["/dev/", "/proc/"].iter().any(|place| word.starts_with(place));
        }
        follows_option = is_option || word.ends_with('<');
    }
    true
}

/// Reads a script. A variable that was filled in before the shell reads it can hold any command.
fn script(text: &str, depth: usize, found: &mut Vec<String>) {
    match depth.checked_sub(1) {
        Some(inner) if !is_open(text) => collect(text, inner, found),
        _ => found.push(UNKNOWN.to_string()),
    }
}

/// True for `NAME=value`, `NAME+=value` and `NAME[0]=value`, which set a variable for the command after it.
fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let name = name.strip_suffix('+').unwrap_or(name);
    let name = name.split_once('[').map_or(name, |(name, _)| name);
    !name.is_empty() && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

#[cfg(test)]
mod tests {
    use super::spellings;

    #[test]
    fn a_script_inside_a_script_is_read() {
        let found = spellings(r#"sudo -u me /bin/bash -c "env A=1 sh -c 'ls; id'""#);
        assert!(found.iter().any(|command| command == "id"), "{found:?}");
    }
}
