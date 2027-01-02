//! Fallback whitespace matching and closest-lines diagnostics for the edit tool.

use similar::TextDiff;

/// How many lines of a closest match an edit error shows before stopping.
const MAX_CLOSEST_LINES: usize = 10;

/// One line of a file with its byte bounds in the original text.
struct LineSpan<'a> {
    start: usize,
    end: usize,
    text: &'a str,
}

/// A unique match found after forgiving trailing spaces or tabs on each line.
pub(crate) struct RelaxedMatch {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) replacement: String,
}

/// Finds a single unambiguous match ignoring trailing spaces and tabs on each line.
pub(crate) fn unique_trailing_space_match(working: &str, old: &str, new: &str) -> Option<RelaxedMatch> {
    let trailing_newline = old.ends_with('\n');
    let needle_body = old.strip_suffix('\n').unwrap_or(old);
    let needle_lines: Vec<&str> = needle_body.split('\n').map(trim_end_ws).collect();
    if needle_lines.is_empty() || needle_lines.iter().all(|line| line.is_empty()) {
        return None;
    }
    let lines = line_spans(working);
    if lines.len() < needle_lines.len() {
        return None;
    }
    let mut found: Option<(usize, usize)> = None;
    for start_idx in 0..=(lines.len() - needle_lines.len()) {
        let window = &lines[start_idx..start_idx + needle_lines.len()];
        if !window
            .iter()
            .zip(&needle_lines)
            .all(|(file_line, needle)| trim_end_ws(file_line.text) == *needle)
        {
            continue;
        }
        let byte_start = window[0].start;
        let last = &window[window.len() - 1];
        let byte_end = if trailing_newline {
            advance_newline(working, last.end)?
        } else {
            last.end
        };
        if found.is_some() {
            return None;
        }
        found = Some((byte_start, byte_end));
    }
    let (start, end) = found?;
    Some(RelaxedMatch {
        start,
        end,
        replacement: new.to_owned(),
    })
}

/// Describes the closest lines in `working` to `old` so the model can see why an edit missed.
pub(crate) fn closest_hint(working: &str, old: &str) -> Option<String> {
    let needle_body = old.strip_suffix('\n').unwrap_or(old);
    let needle_lines: Vec<&str> = needle_body.split('\n').collect();
    let lines = line_spans(working);
    if needle_lines.is_empty() || lines.is_empty() {
        return None;
    }
    let window_len = needle_lines.len().min(lines.len());
    let needle_norm = normalize_block(&needle_lines);
    let (best_idx, best_ratio) = best_window(&lines, window_len, &needle_norm)?;
    if best_ratio < 0.45 {
        return None;
    }
    let shown_len = window_len.min(MAX_CLOSEST_LINES);
    let first_line = best_idx + 1;
    let last_line = best_idx + window_len;
    let percent = (best_ratio * 100.0).round() as u32;
    let mut out = if first_line == last_line {
        format!("Closest match (line {first_line}, {percent}% similar):\n")
    } else {
        format!("Closest match (lines {first_line}-{last_line}, {percent}% similar):\n")
    };
    for offset in 0..shown_len {
        let num = first_line + offset;
        let text = lines[best_idx + offset].text;
        out.push_str(&format!("  {num} | {text}\n"));
    }
    if window_len > shown_len {
        out.push_str(&format!("  ... ({} more lines)\n", window_len - shown_len));
    }
    out.push_str("Copy the exact text from the file without line numbers.");
    Some(out)
}

fn best_window(lines: &[LineSpan<'_>], window_len: usize, needle_norm: &str) -> Option<(usize, f32)> {
    let needle_first = needle_norm.lines().next().unwrap_or_default();
    let mut candidates: Vec<(usize, f32)> = Vec::new();
    for idx in 0..=(lines.len() - window_len) {
        let slice = &lines[idx..idx + window_len];
        if lines.len() > 400 && !quick_overlap(slice, needle_first, needle_norm) {
            continue;
        }
        let block = slice.iter().map(|line| line.text.trim()).collect::<Vec<_>>().join("\n");
        let ratio = TextDiff::from_chars(&block, needle_norm).ratio();
        candidates.push((idx, ratio));
    }
    candidates.into_iter().max_by(|left, right| left.1.total_cmp(&right.1))
}

fn quick_overlap(slice: &[LineSpan<'_>], needle_first: &str, needle_norm: &str) -> bool {
    if needle_first.is_empty() {
        return true;
    }
    let token = needle_first
        .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
        .find(|part| part.len() >= 3);
    match token {
        Some(word) => slice.iter().any(|line| line.text.contains(word)),
        None => slice.iter().any(|line| needle_norm.contains(line.text.trim())),
    }
}

fn normalize_block(lines: &[&str]) -> String {
    lines.iter().map(|line| line.trim()).collect::<Vec<_>>().join("\n")
}

fn trim_end_ws(line: &str) -> &str {
    line.trim_end_matches([' ', '\t', '\r'])
}

fn advance_newline(text: &str, end: usize) -> Option<usize> {
    let rest = text.get(end..)?;
    if rest.starts_with("\r\n") {
        Some(end + 2)
    } else if rest.starts_with('\n') {
        Some(end + 1)
    } else {
        None
    }
}

fn line_spans(text: &str) -> Vec<LineSpan<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    for (idx, ch) in text.char_indices() {
        if ch == '\n' {
            let end = if idx > start && text.as_bytes()[idx - 1] == b'\r' {
                idx - 1
            } else {
                idx
            };
            out.push(LineSpan {
                start,
                end,
                text: &text[start..end],
            });
            start = idx + 1;
        }
    }
    if start < text.len() || text.is_empty() {
        out.push(LineSpan {
            start,
            end: text.len(),
            text: &text[start..],
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{closest_hint, unique_trailing_space_match};

    #[test]
    fn unique_trailing_space_match_forgives_trailing_spaces_when_unambiguous() {
        let file = "fn demo() {   \n    let x = 1;\t\n}\n";
        let matched = unique_trailing_space_match(
            file,
            "fn demo() {\n    let x = 1;\n}\n",
            "fn demo() {\n    let x = 2;\n}\n",
        );
        assert!(matched.is_some());
        if let Some(matched) = matched {
            assert_eq!(&file[matched.start..matched.end], file);
        }
    }

    #[test]
    fn unique_trailing_space_match_refuses_ambiguous_sites() {
        let file = "let a = 1;  \nlet a = 1;\t\n";
        assert!(unique_trailing_space_match(file, "let a = 1;", "let a = 2;").is_none());
    }

    #[test]
    fn closest_hint_names_line_numbers_for_near_miss() {
        let file = "fn alpha() {}\nfn beta(count: usize) {\n    println!(\"{count}\");\n}\n";
        let hint = closest_hint(file, "fn beta(count: u32) {\n    println!(\"{count}\");\n}");
        assert!(
            hint.as_deref()
                .is_some_and(|text| text.contains("lines 2-4") && text.contains("2 | fn beta(count: usize)"))
        );
    }

    #[test]
    fn closest_hint_stays_silent_when_nothing_is_similar() {
        let file = "alpha\nbeta\ngamma\n";
        assert!(closest_hint(file, "zzzzzzzzzzzzzzzzzzzzzz").is_none());
    }
}
