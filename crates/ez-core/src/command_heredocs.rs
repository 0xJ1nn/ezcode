//! Leaves out Unix here-document bodies before a line is read as PowerShell.

/// The text of a line without the bodies fed through Unix here-documents.
pub(crate) fn without_heredocs(line: &str) -> String {
    let mut out = String::new();
    let mut quote: Option<char> = None;
    let mut skipping: Option<String> = None;
    let mut here_string: Option<char> = None;
    for text in line.split_inclusive('\n') {
        if let Some(delimiter) = &skipping {
            if text.trim() == delimiter {
                skipping = None;
            }
            continue;
        }
        let trimmed = text.trim_end_matches(['\r', '\n']);
        if let Some(marker) = here_string {
            out.push_str(text);
            let end = if marker == '"' { "\"@" } else { "'@" };
            if trimmed.trim_start().starts_with(end) {
                here_string = None;
            }
            continue;
        }
        out.push_str(text);
        if quote.is_none() && (trimmed.ends_with("@\"") || trimmed.ends_with("@'")) {
            here_string = Some(if trimmed.ends_with("@\"") { '"' } else { '\'' });
            continue;
        }
        if let Some(delimiter) = scan_line(text, &mut quote) {
            skipping = Some(delimiter);
        }
    }
    out
}

/// Finds a here-document header outside quotes and returns its delimiter.
fn scan_line(text: &str, quote: &mut Option<char>) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let mut after_space = true;
    while at < chars.len() {
        let ch = chars[at];
        if let Some(open) = *quote {
            if open == '\'' {
                if ch == '\'' {
                    if chars.get(at + 1) == Some(&'\'') {
                        at += 2;
                        continue;
                    }
                    *quote = None;
                }
            } else if ch == '`' {
                at += 2;
                continue;
            } else if ch == '"' {
                *quote = None;
            }
            at += 1;
            continue;
        }
        match ch {
            '\'' | '"' => *quote = Some(ch),
            '`' => {
                at += 2;
                continue;
            }
            '#' if after_space => break,
            '<' if chars.get(at + 1) == Some(&'<') => {
                if let Some(delimiter) = delimiter(&chars[at + 2..]) {
                    return Some(delimiter);
                }
            }
            _ => {}
        }
        after_space = ch.is_whitespace();
        at += 1;
    }
    None
}

fn delimiter(rest: &[char]) -> Option<String> {
    let mut at = 0;
    if rest.first() == Some(&'-') {
        at += 1;
    }
    while rest.get(at).is_some_and(|ch| matches!(ch, ' ' | '\t')) {
        at += 1;
    }
    let quote = rest.get(at).copied().filter(|ch| matches!(ch, '\'' | '"'));
    if quote.is_some() {
        at += 1;
    }
    let mut mark = String::new();
    while let Some(&ch) = rest.get(at) {
        if quote.is_some_and(|open| ch == open) {
            break;
        }
        if quote.is_none() && (ch.is_whitespace() || matches!(ch, ';' | '|' | '&' | '<' | '>')) {
            break;
        }
        mark.push(ch);
        at += 1;
    }
    (!mark.is_empty()).then_some(mark)
}
