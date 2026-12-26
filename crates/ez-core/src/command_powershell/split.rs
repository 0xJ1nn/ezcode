//! Splits a PowerShell line at unquoted separators and pulls out inner scripts.

use std::iter::Peekable;
use std::str::Chars;

use crate::command_words::{QUOTED, UNKNOWN};

#[derive(Default)]
pub(super) struct Pieces {
    pub(super) segments: Vec<String>,
    pub(super) inner: Vec<String>,
}

pub(super) fn split(text: &str) -> Pieces {
    let mut pieces = Pieces::default();
    let mut current = String::new();
    let mut leading = false;
    let mut chars = text.chars().peekable();
    let mut quote: Option<char> = None;
    let mut block_comment = false;
    while let Some(ch) = chars.next() {
        if block_comment {
            if ch == '#' && chars.peek() == Some(&'>') {
                chars.next();
                block_comment = false;
            }
            continue;
        }
        if let Some(open) = quote {
            if !quoted_char(open, ch, &mut chars, &mut current, &mut pieces.inner) {
                quote = None;
            }
            continue;
        }
        match ch {
            '#' if current.trim().is_empty() || current.ends_with(char::is_whitespace) => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        break;
                    }
                }
                flush(&mut current, &mut pieces, &mut leading);
            }
            '<' if chars.peek() == Some(&'#') => {
                chars.next();
                block_comment = true;
            }
            '\'' | '"' => {
                quote = Some(ch);
                current.push(ch);
            }
            '$' if chars.peek() == Some(&'(') => {
                chars.next();
                pieces.inner.push(group(&mut chars));
                current.push(UNKNOWN);
            }
            '`' => {
                current.push(ch);
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            '(' | '{' => {
                let nested = group(&mut chars);
                pieces.inner.push(nested);
                if current.trim().is_empty() {
                    current.clear();
                    leading = true;
                } else {
                    current.push_str(&format!(" {UNKNOWN} "));
                }
            }
            ';' | '\n' | '|' | '&' => flush(&mut current, &mut pieces, &mut leading),
            _ => current.push(ch),
        }
    }
    flush(&mut current, &mut pieces, &mut leading);
    pieces
}

/// Reads one character inside quotes in a line, returning whether the quote is still open.
fn quoted_char(
    open: char,
    ch: char,
    chars: &mut Peekable<Chars<'_>>,
    current: &mut String,
    inner: &mut Vec<String>,
) -> bool {
    if open == '\'' {
        current.push(ch);
        if ch != '\'' {
            return true;
        }
        if chars.peek() == Some(&'\'') {
            current.push(chars.next().unwrap_or(ch));
            return true;
        }
        return false;
    }
    if ch == '`' {
        current.push(ch);
        if let Some(next) = chars.next() {
            current.push(next);
        }
        return true;
    }
    if ch == '$' && chars.peek() == Some(&'(') {
        chars.next();
        inner.push(group(chars));
        current.push(QUOTED);
        return true;
    }
    current.push(ch);
    ch != '"'
}

fn flush(current: &mut String, pieces: &mut Pieces, leading: &mut bool) {
    let mut segment = current.trim().to_owned();
    if *leading && !segment.is_empty() {
        segment = format!("{UNKNOWN} {segment}");
    }
    if !segment.is_empty() {
        pieces.segments.push(segment);
    }
    current.clear();
    *leading = false;
}

/// Reads a balanced group starting after its opening delimiter.
fn group(chars: &mut Peekable<Chars<'_>>) -> String {
    let mut text = String::new();
    let mut depth = 1usize;
    let mut quote: Option<char> = None;
    while let Some(ch) = chars.next() {
        if let Some(mark) = quote {
            text.push(ch);
            if mark == '\'' && ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    text.push(chars.next().unwrap_or(ch));
                } else {
                    quote = None;
                }
            } else if mark == '"' && (ch == '"' || ch == '`') {
                if ch == '`' && chars.peek().is_some() {
                    text.push(chars.next().unwrap_or(ch));
                } else if ch == '"' {
                    quote = None;
                }
            }
            continue;
        }
        match ch {
            '\'' | '"' => {
                quote = Some(ch);
                text.push(ch);
            }
            '`' => {
                text.push(ch);
                if let Some(next) = chars.next() {
                    text.push(next);
                }
            }
            '(' | '{' => {
                depth += 1;
                text.push(ch);
            }
            ')' | '}' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                text.push(ch);
            }
            _ => text.push(ch),
        }
    }
    text
}
