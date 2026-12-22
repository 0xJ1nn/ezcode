//! Inline markdown, wrapping and code syntax colouring from `brand/tui/src/transcript.js`.

use ratatui::style::{Modifier, Style};

use crate::theme::Palette;

/// One styled run of text.
pub type Span = (String, Style);

/// One parsed markdown block inside a reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    /// Wrapped paragraph text.
    Paragraph(String),
    /// Bullet list item text.
    Item(String),
    /// Fenced code block with its title and raw lines.
    Code {
        /// Fence info or path shown in the top edge.
        title: String,
        /// Code lines without fences.
        lines: Vec<String>,
    },
}

/// Splits `text` into inline code (cyan) and bold (bold ink) runs.
pub fn inline_segs(text: &str, base: Style, pal: Palette) -> Vec<Span> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let bold = rest.find("**");
        let code = rest.find('`');
        let (idx, is_bold) = match (bold, code) {
            (None, None) => break,
            (Some(b), None) => (b, true),
            (None, Some(c)) => (c, false),
            (Some(b), Some(c)) if b <= c => (b, true),
            (Some(_), Some(c)) => (c, false),
        };
        if idx > 0 {
            out.push((rest[..idx].to_owned(), base));
        }
        let tail = &rest[idx..];
        if is_bold {
            if let Some(end) = tail[2..].find("**") {
                out.push((tail[2..2 + end].to_owned(), pal.ink_bold()));
                rest = &tail[2 + end + 2..];
                continue;
            }
            out.push((tail[..2].to_owned(), base));
            rest = &tail[2..];
        } else if let Some(end) = tail[1..].find('`') {
            out.push((tail[1..1 + end].to_owned(), pal.cyan()));
            rest = &tail[1 + end + 1..];
        } else {
            out.push((tail[..1].to_owned(), base));
            rest = &tail[1..];
        }
    }
    if !rest.is_empty() {
        out.push((rest.to_owned(), base));
    }
    out
}

/// Wraps styled runs to `width`, indenting continuation and first lines by `indent` spaces.
pub fn wrap_segs(segs: &[Span], width: usize, indent: usize, pal: Palette) -> Vec<Vec<Span>> {
    let limit = width.saturating_sub(indent).max(1);
    let mut words: Vec<Span> = Vec::new();
    for (text, style) in segs {
        for token in split_runs(text) {
            words.push((token, *style));
        }
    }
    let mut lines: Vec<Vec<Span>> = Vec::new();
    let mut cur: Vec<Span> = Vec::new();
    let mut used = 0usize;
    for (word, style) in words {
        let len = word.chars().count();
        if word.chars().all(char::is_whitespace) {
            if used > 0 {
                cur.push((" ".to_owned(), pal.text()));
                used += 1;
            }
            continue;
        }
        if used + len > limit && used > 0 {
            while cur.last().is_some_and(|(t, _)| t == " ") {
                cur.pop();
            }
            lines.push(cur);
            cur = Vec::new();
            used = 0;
        }
        cur.push((word, style));
        used += len;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if indent > 0 {
        for line in &mut lines {
            line.insert(0, (" ".repeat(indent), pal.text()));
        }
    }
    lines
}

fn split_runs(text: &str) -> Vec<String> {
    let mut runs = Vec::new();
    let mut cur = String::new();
    let mut space: Option<bool> = None;
    for ch in text.chars() {
        let is_space = ch.is_whitespace();
        if let Some(prev) = space
            && prev != is_space
            && !cur.is_empty()
        {
            runs.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
        space = Some(is_space);
    }
    if !cur.is_empty() {
        runs.push(cur);
    }
    runs
}

/// Parses reply markdown into paragraphs, bullet items and fenced code blocks.
pub fn parse_markdown(text: &str) -> Vec<MdBlock> {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim_start();
        if trimmed.starts_with("```") {
            flush_para(&mut para, &mut blocks);
            let info = trimmed.trim_start_matches('`').trim();
            let title = if info.is_empty() {
                "code".to_owned()
            } else {
                info.to_owned()
            };
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i].to_owned());
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push(MdBlock::Code { title, lines: code });
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            flush_para(&mut para, &mut blocks);
            blocks.push(MdBlock::Item(item.to_owned()));
        } else if trimmed.is_empty() {
            flush_para(&mut para, &mut blocks);
        } else {
            para.push(trimmed);
        }
        i += 1;
    }
    flush_para(&mut para, &mut blocks);
    blocks
}

fn flush_para(para: &mut Vec<&str>, blocks: &mut Vec<MdBlock>) {
    if !para.is_empty() {
        blocks.push(MdBlock::Paragraph(para.join(" ")));
        para.clear();
    }
}

const KEYWORDS: &[&str] = &[
    "export", "async", "function", "const", "let", "return", "await", "if", "else", "import", "from", "new", "throw",
    "for", "of",
];

/// Formats one code line with a line number and syntax colours, matching `T.code`.
pub fn code_line(line: &str, number: usize, pal: Palette) -> Vec<Span> {
    let mut segs = vec![(format!("{number:>3}  "), pal.line())];
    let parts = split_code(line);
    let mut comment = false;
    for (idx, part) in parts.iter().enumerate() {
        if comment || part.starts_with("//") {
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
