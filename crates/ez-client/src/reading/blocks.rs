//! Splits a reply into blocks, line by line.

/// One block of a reply. Texts still hold their inline signs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    /// A heading and its level, 1 to 6.
    Heading(usize, String),
    /// A paragraph. Its line breaks are the writer's own and stay.
    Paragraph(Vec<String>),
    /// One entry of a list.
    Item {
        /// How deep it is nested, 0 at the top.
        depth: usize,
        /// `•`, a number such as `2.`, or a box for a task.
        marker: String,
        /// Its lines.
        lines: Vec<String>,
    },
    /// A quotation.
    Quote(Vec<String>),
    /// A line across.
    Rule,
    /// A table. Every row has as many cells as the head.
    Table {
        /// The head.
        head: Vec<String>,
        /// The rows under it.
        rows: Vec<Vec<String>>,
    },
    /// Code between fences.
    Code {
        /// What the opening fence says, such as a language or a path.
        title: String,
        /// The lines between the fences.
        lines: Vec<String>,
    },
}

/// Parses a reply, finished or still arriving.
pub fn parse(text: &str) -> Vec<MdBlock> {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks: Vec<MdBlock> = Vec::new();
    let mut at = 0;
    // A blank line ends a paragraph; without one, a plain line belongs to what is above it.
    let mut joins = false;
    while at < lines.len() {
        let line = lines[at];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            joins = false;
            at += 1;
            continue;
        }
        if let Some(fence) = fence(trimmed) {
            at = code(&lines, at, fence, &mut blocks);
            joins = false;
            continue;
        }
        if let Some(end) = table(&lines, at, &mut blocks) {
            at = end;
            joins = false;
            continue;
        }
        at += 1;
        if let Some(heading) = heading(trimmed) {
            blocks.push(heading);
            joins = false;
        } else if is_rule(trimmed) {
            blocks.push(MdBlock::Rule);
            joins = false;
        } else if let Some(item) = item(line) {
            blocks.push(item);
            joins = true;
        } else if let Some(quoted) = trimmed.strip_prefix('>') {
            let quoted = quoted.trim_start().to_owned();
            match blocks.last_mut() {
                Some(MdBlock::Quote(lines)) if joins => lines.push(quoted),
                _ => blocks.push(MdBlock::Quote(vec![quoted])),
            }
            joins = true;
        } else {
            let text = trimmed.to_owned();
            match blocks.last_mut() {
                Some(MdBlock::Paragraph(lines) | MdBlock::Item { lines, .. } | MdBlock::Quote(lines)) if joins => {
                    lines.push(text);
                }
                _ => blocks.push(MdBlock::Paragraph(vec![text])),
            }
            joins = true;
        }
    }
    blocks
}

/// How many bytes of a reply that still arrives [`parse`] reads the same whatever follows: all up to the last
/// blank line outside of code.
pub fn settled(text: &str) -> usize {
    let (mut settled, mut at) = (0, 0);
    let mut open: Option<&str> = None;
    for line in text.split_inclusive('\n') {
        at += line.len();
        let trimmed = line.trim();
        if let Some(mark) = open {
            if closes(trimmed, mark) {
                open = None;
            }
        } else if trimmed.is_empty() && line.ends_with('\n') {
            settled = at;
        } else {
            open = fence(trimmed);
        }
    }
    settled
}

/// Whether a line ends the code that `fence` began.
fn closes(line: &str, fence: &str) -> bool {
    line.starts_with(fence) && line.trim_start_matches(&fence[..1]).is_empty()
}

fn fence(line: &str) -> Option<&str> {
    let mark = ["```", "~~~"].into_iter().find(|mark| line.starts_with(mark))?;
    let sign = mark.chars().next()?;
    Some(&line[..line.len() - line.trim_start_matches(sign).len()])
}

fn code(lines: &[&str], start: usize, fence: &str, blocks: &mut Vec<MdBlock>) -> usize {
    let indent = lines[start].len() - lines[start].trim_start().len();
    let title = lines[start].trim()[fence.len()..].trim();
    let inside = &lines[start + 1..];
    let length = inside
        .iter()
        .position(|line| closes(line.trim(), fence))
        .unwrap_or(inside.len());
    let body = inside[..length].iter().map(|line| {
        let spaces = line.len() - line.trim_start_matches(' ').len();
        line[spaces.min(indent)..].to_owned()
    });
    blocks.push(MdBlock::Code {
        title: if title.is_empty() { "code" } else { title }.to_owned(),
        lines: body.collect(),
    });
    start + 1 + length + 1
}

fn heading(line: &str) -> Option<MdBlock> {
    let text = line.trim_start_matches('#');
    let level = line.len() - text.len();
    let text = text.strip_prefix(' ').filter(|_| (1..=6).contains(&level))?;
    Some(MdBlock::Heading(
        level,
        text.trim().trim_end_matches('#').trim_end().to_owned(),
    ))
}

fn is_rule(line: &str) -> bool {
    ['-', '*', '_'].into_iter().any(|sign| {
        line.chars().all(|ch| ch == sign || ch == ' ') && line.chars().filter(|ch| *ch == sign).count() >= 3
    })
}

fn item(line: &str) -> Option<MdBlock> {
    let text = line.trim_start();
    let depth = (line.len() - text.len()) / 2;
    let bullet = ["- ", "* ", "+ ", "• "].iter().find_map(|sign| text.strip_prefix(sign));
    let (marker, rest) = match bullet {
        Some(rest) => task(rest).unwrap_or(("•".to_owned(), rest)),
        None => {
            let digits = text.len() - text.trim_start_matches(|ch: char| ch.is_ascii_digit()).len();
            let rest = text[digits..].strip_prefix(['.', ')'])?.strip_prefix(' ')?;
            if !(1..=4).contains(&digits) {
                return None;
            }
            (format!("{}.", &text[..digits]), rest)
        }
    };
    Some(MdBlock::Item {
        depth: depth.min(6),
        marker,
        lines: vec![rest.trim().to_owned()],
    })
}

fn task(text: &str) -> Option<(String, &str)> {
    let done = ["[x] ", "[X] "].iter().find_map(|sign| text.strip_prefix(sign));
    match done {
        Some(rest) => Some(("✓".to_owned(), rest)),
        None => text.strip_prefix("[ ] ").map(|rest| ("○".to_owned(), rest)),
    }
}

/// A table is a row, then a line of dashes, then rows. Returns the line after it.
fn table(lines: &[&str], at: usize, blocks: &mut Vec<MdBlock>) -> Option<usize> {
    let under = lines.get(at + 1)?.trim();
    let is_line = under.contains('-') && under.contains('|') && under.chars().all(|ch| "-|: ".contains(ch));
    if !lines[at].contains('|') || !is_line {
        return None;
    }
    let head = cells(lines[at]);
    let end = (at + 2..lines.len())
        .find(|row| lines[*row].trim().is_empty() || !lines[*row].contains('|'))
        .unwrap_or(lines.len());
    let rows = lines[at + 2..end].iter().map(|line| {
        let mut row = cells(line);
        if row.len() > head.len() {
            // More cells than the head has: the rest belongs to the last one.
            let rest = row.split_off(head.len().max(1) - 1).join(" | ");
            row.push(rest);
        }
        row.resize(head.len(), String::new());
        row
    });
    let rows = rows.collect();
    blocks.push(MdBlock::Table { head, rows });
    Some(end)
}

fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);
    let mut cells = vec![String::new()];
    let mut in_code = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '|' && !in_code {
            cells.push(String::new());
            continue;
        }
        in_code ^= ch == '`';
        let escaped = ch == '\\' && chars.next_if_eq(&'|').is_some();
        if let Some(cell) = cells.last_mut() {
            cell.push(if escaped { '|' } else { ch });
        }
    }
    cells.iter().map(|cell| cell.trim().to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::{MdBlock, parse};

    fn lines(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| (*line).to_owned()).collect()
    }

    fn item(depth: usize, marker: &str, text: &[&str]) -> MdBlock {
        MdBlock::Item {
            depth,
            marker: marker.to_owned(),
            lines: lines(text),
        }
    }

    #[test]
    fn line_breaks_stay_and_blank_lines_part_paragraphs() {
        assert_eq!(
            parse("1 one\ntwo\n\nthree"),
            [
                MdBlock::Paragraph(lines(&["1 one", "two"])),
                MdBlock::Paragraph(lines(&["three"]))
            ]
        );
    }

    #[test]
    fn lists_nest_count_and_carry_on() {
        assert_eq!(
            parse("- a\n  more\n  - [x] b\n    1. c\n- [ ] d\n12) e"),
            [
                item(0, "•", &["a", "more"]),
                item(1, "✓", &["b"]),
                item(2, "1.", &["c"]),
                item(0, "○", &["d"]),
                item(0, "12.", &["e"]),
            ]
        );
    }

    #[test]
    fn headings_rules_and_quotes() {
        assert_eq!(
            parse("## Fixes ##\n#hashtag\n---\n> one\n> two"),
            [
                MdBlock::Heading(2, "Fixes".to_owned()),
                MdBlock::Paragraph(lines(&["#hashtag"])),
                MdBlock::Rule,
                MdBlock::Quote(lines(&["one", "two"])),
            ]
        );
    }

    #[test]
    fn a_fence_ends_only_at_its_own_kind_or_with_the_text() {
        let code = |title: &str, body: &[&str]| MdBlock::Code {
            title: title.to_owned(),
            lines: lines(body),
        };
        assert_eq!(
            parse("````md\n```\n- x\n````\nafter"),
            [code("md", &["```", "- x"]), MdBlock::Paragraph(lines(&["after"]))]
        );
        assert_eq!(parse("```rust\nlet a = 1;"), [code("rust", &["let a = 1;"])]);
        assert_eq!(parse("  ```\n  a\n    b\n  ```"), [code("code", &["a", "  b"])]);
    }

    #[test]
    fn tables_keep_every_cell() {
        assert_eq!(
            parse("| a | b |\n|---|:-:|\n| 1 | `x|y` |\n| 2 |\n| 3 | 4 | 5 |\n\nend"),
            [
                MdBlock::Table {
                    head: lines(&["a", "b"]),
                    rows: vec![lines(&["1", "`x|y`"]), lines(&["2", ""]), lines(&["3", "4 | 5"])],
                },
                MdBlock::Paragraph(lines(&["end"])),
            ]
        );
        assert_eq!(parse("a | b"), [MdBlock::Paragraph(lines(&["a | b"]))]);
    }
}
