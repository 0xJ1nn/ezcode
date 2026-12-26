//! Reads the commands a PowerShell line can run, so deny rules hold on Windows too.

use std::iter::Peekable;
use std::str::Chars;

use crate::command_words::{QUOTED, UNKNOWN};

/// How deep scripts inside scripts are followed before they count as an unknown command.
const DEPTH: usize = 8;

/// Every way a PowerShell line can name a command: as written, lowercased, aliased and unwrapped.
pub(crate) fn spellings(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    collect(line, DEPTH, &mut found);
    found
}

fn collect(text: &str, depth: usize, found: &mut Vec<String>) {
    if depth == 0 {
        found.push(UNKNOWN.to_string());
        return;
    }
    let pieces = split(text);
    for inner in pieces.inner {
        collect(&inner, depth - 1, found);
    }
    for segment in pieces.segments {
        let mut words = words(&segment);
        let Some(first) = words.first() else {
            continue;
        };
        if first.contains(QUOTED) && !first.contains(UNKNOWN) {
            words[0] = first.rsplit(['\\', '/']).next().unwrap_or(first).to_owned();
        }
        let first = &words[0];
        if first == "=" || words.get(1).is_some_and(|word| word == "=") {
            continue;
        }
        let command = words.join(" ");
        found.push(command.clone());
        let lower = lower_first(&words);
        if lower != command {
            found.push(lower);
        }
        add_aliases(&words, found);
        if let Some(script) = nested_script(&words) {
            collect(&script, depth - 1, found);
        }
    }
}

mod split;

use split::split;

fn words(segment: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut chars = segment.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(ch) = chars.next() {
        if let Some(mark) = quote {
            if !quoted_word_char(mark, ch, &mut chars, &mut word) {
                quote = None;
            }
            continue;
        }
        match ch {
            ' ' | '\t' | '\r' | '\n' => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            '\'' | '"' => {
                quote = Some(ch);
                started = true;
            }
            '`' | '$' => {
                started = true;
                read_word_mark(ch, &mut chars, &mut word);
            }
            _ => {
                started = true;
                word.push(ch);
            }
        }
    }
    if started {
        words.push(word);
    }
    if words.first().is_some_and(|word| word == "." || word == "&") {
        words.remove(0);
    }
    words
}

/// Reads one character inside a quoted word, returning whether the quote is still open.
fn quoted_word_char(mark: char, ch: char, chars: &mut Peekable<Chars<'_>>, word: &mut String) -> bool {
    if mark == '\'' {
        if ch == '\'' {
            if chars.peek() == Some(&'\'') {
                chars.next();
                word.push('\'');
                return true;
            }
            return false;
        }
        word.push(ch);
        return true;
    }
    if ch == '"' {
        return false;
    }
    match ch {
        '`' => {
            if let Some(next) = chars.next() {
                word.push(escaped(next));
            }
        }
        '$' => {
            let found = variable(chars);
            word.push(if found == UNKNOWN { QUOTED } else { found });
        }
        _ => word.push(ch),
    }
    true
}

fn read_word_mark(ch: char, chars: &mut Peekable<Chars<'_>>, word: &mut String) {
    if ch != '`' {
        word.push(variable(chars));
        return;
    }
    match chars.next() {
        Some('\r') => drop(chars.next_if_eq(&'\n')),
        Some('\n') | None => {}
        Some(next) => word.push(escaped(next)),
    }
}

fn escaped(ch: char) -> char {
    match ch {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        '0' => '\0',
        other => other,
    }
}

/// Reads a variable after `$`; what it holds is unknown to a rule.
fn variable(chars: &mut Peekable<Chars<'_>>) -> char {
    if chars.peek() == Some(&'{') {
        chars.next();
        for ch in chars.by_ref() {
            if ch == '}' {
                break;
            }
        }
        return UNKNOWN;
    }
    let named = chars.peek().is_some_and(|ch| is_variable_char(*ch));
    while chars.next_if(|ch| is_variable_char(*ch)).is_some() {}
    if named { UNKNOWN } else { '$' }
}

fn is_variable_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | ':' | '?' | '^' | '$')
}

fn lower_first(words: &[String]) -> String {
    let mut out = words.to_vec();
    if let Some(first) = out.first_mut() {
        *first = first.to_lowercase();
    }
    out.join(" ")
}

fn add_aliases(words: &[String], found: &mut Vec<String>) {
    let Some(first) = words.first() else {
        return;
    };
    let name = first.rsplit(['\\', '/']).next().unwrap_or(first).to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    if name != first.to_ascii_lowercase() {
        let mut spelling = words.to_vec();
        spelling[0] = name.to_owned();
        found.push(spelling.join(" "));
    }
    const GROUPS: [&[&str]; 8] = [
        &["rm", "remove-item", "del", "erase", "rd", "rmdir"],
        &["cat", "get-content", "type"],
        &["ls", "get-childitem", "dir"],
        &["cp", "copy-item", "copy"],
        &["mv", "move-item", "move"],
        &["curl", "invoke-webrequest", "iwr", "wget"],
        &["kill", "stop-process"],
        &["ps", "get-process"],
    ];
    for group in GROUPS {
        if group.contains(&name) {
            for alias in group {
                if *alias == name {
                    continue;
                }
                let mut spelling = words.to_vec();
                spelling[0] = (*alias).to_owned();
                found.push(spelling.join(" "));
            }
        }
    }
}

fn nested_script(words: &[String]) -> Option<String> {
    let first = words.first()?;
    let name = first.rsplit(['\\', '/']).next().unwrap_or(first).to_ascii_lowercase();
    if matches!(
        name.as_str(),
        "powershell" | "powershell.exe" | "pwsh" | "pwsh.exe" | "cmd" | "cmd.exe"
    ) {
        let mut at = 1;
        while at < words.len() {
            let option = words[at].to_ascii_lowercase();
            if matches!(
                option.as_str(),
                "-command" | "-c" | "/c" | "/k" | "-encodedcommand" | "-enc"
            ) {
                if option.starts_with("-enc") || option == "-encodedcommand" {
                    return Some(UNKNOWN.to_string());
                }
                let script = words.get(at + 1..)?.join(" ");
                return Some(script);
            }
            at += 1;
        }
    }
    if matches!(name.as_str(), "invoke-expression" | "iex") && words.len() > 1 {
        return Some(words[1..].join(" "));
    }
    if matches!(name.as_str(), "start-process" | "saps" | "start") {
        return Some(UNKNOWN.to_string());
    }
    None
}
