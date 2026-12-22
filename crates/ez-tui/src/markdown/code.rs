//! Colours for one line of code: strings, numbers, comments and the words most languages share.

use ratatui::style::{Modifier, Style};

use crate::kit::Segs;
use crate::theme::Palette;

const KEYWORDS: &[&str] = &[
    "as",
    "async",
    "await",
    "break",
    "case",
    "class",
    "const",
    "continue",
    "def",
    "default",
    "do",
    "elif",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "fn",
    "for",
    "from",
    "func",
    "function",
    "if",
    "impl",
    "import",
    "in",
    "interface",
    "let",
    "match",
    "mod",
    "mut",
    "new",
    "nil",
    "None",
    "null",
    "of",
    "package",
    "pub",
    "raise",
    "return",
    "self",
    "static",
    "struct",
    "switch",
    "this",
    "throw",
    "trait",
    "true",
    "True",
    "False",
    "try",
    "type",
    "use",
    "var",
    "where",
    "while",
    "with",
    "yield",
];

/// Formats one code line with a line number and syntax colours, matching `T.code`.
pub fn code_line(line: &str, number: usize, pal: Palette) -> Segs {
    let mut segs = vec![(format!("{number:>3}  "), pal.line())];
    let parts = split_code(line);
    let mut comment = false;
    // `#` opens a comment in many languages, and an attribute in a few; either reads well quiet.
    let first = parts.iter().position(|part| !part.trim().is_empty()).unwrap_or(0);
    for (idx, part) in parts.iter().enumerate() {
        if comment || part.starts_with("//") || (idx == first && part.starts_with('#')) {
            comment = true;
            segs.push((part.clone(), pal.line().add_modifier(Modifier::ITALIC)));
            continue;
        }
        let next = parts[idx + 1..]
            .iter()
            .find(|p| !p.chars().all(char::is_whitespace))
            .map(String::as_str);
        segs.push((part.clone(), code_style(part, next, pal)));
    }
    segs
}

fn code_style(part: &str, next: Option<&str>, pal: Palette) -> Style {
    if KEYWORDS.contains(&part) {
        pal.vio()
    } else if part.starts_with('"') || part.starts_with('\'') {
        pal.ok()
    } else if !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()) {
        pal.warn()
    } else if matches!(part, "(" | ")" | "{" | "}" | "." | "," | "=") {
        pal.dim()
    } else if next == Some("(") {
        pal.acc()
    } else {
        pal.text()
    }
}

fn split_code(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '"' || ch == '\'' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != ch {
                j += 1;
            }
            if j < chars.len() {
                j += 1;
            }
            out.push(chars[i..j].iter().collect());
            i = j;
        } else if ch.is_whitespace() {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            out.push(chars[i..j].iter().collect());
            i = j;
        } else if "(){}.,=".contains(ch) {
            out.push(ch.to_string());
            i += 1;
        } else {
            let mut j = i + 1;
            while j < chars.len() {
                let next = chars[j];
                if next == '"' || next == '\'' || next.is_whitespace() || "(){}.,=".contains(next) {
                    break;
                }
                j += 1;
            }
            out.push(chars[i..j].iter().collect());
            i = j;
        }
    }
    out
}
