//! What changed in a file, read from its unified diff into numbered lines.

use ez_protocol::FileDiff;

use crate::files::slashed;

/// What happened to a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    /// It is as it was.
    Kept,
    /// It is new.
    Added,
    /// It is gone.
    Removed,
}

/// One line of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// What happened to it.
    pub fate: Fate,
    /// Its number: in the new file, or in the old one when it is gone.
    pub number: usize,
    /// Its words, with spaces for tabs.
    pub words: String,
    /// Whether lines were left out between this one and the one before.
    pub apart: bool,
}

/// One changed file.
#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    /// Its path in the project.
    pub path: String,
    /// Its lines, or nothing when it is not text.
    pub lines: Option<Vec<Line>>,
    /// The width of its longest line, in the widths of a letter.
    pub wide: f32,
}

impl From<FileDiff> for Diff {
    fn from(file: FileDiff) -> Self {
        let is_text = file.diff.is_empty() || file.diff.starts_with("@@ ");
        let lines = is_text.then(|| read(&file.diff));
        let widths = lines.iter().flatten().map(|line| width(&line.words));
        Self {
            path: slashed(&file.file.path),
            wide: widths.fold(0.0, f32::max),
            lines,
        }
    }
}

/// How many letters wide a line is. A sign of another script can be nearly twice as wide as a letter.
fn width(words: &str) -> f32 {
    let one = |sign: char| if sign.is_ascii() { 1.0 } else { 2.0 };
    words.chars().map(one).sum()
}

fn read(diff: &str) -> Vec<Line> {
    let (mut old, mut new, mut apart) = (0, 0, false);
    let mut lines: Vec<Line> = Vec::new();
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ ") {
            let mut starts = header.split_whitespace().map(start);
            old = starts.next().flatten().unwrap_or(1);
            new = starts.next().flatten().unwrap_or(1);
            apart = !lines.is_empty();
            continue;
        }
        let (fate, words) = match line.split_at_checked(1) {
            Some(("+", words)) => (Fate::Added, words),
            Some(("-", words)) => (Fate::Removed, words),
            Some((" ", words)) => (Fate::Kept, words),
            // An empty line that was kept, and the remark that the file ends without a new line.
            None => (Fate::Kept, ""),
            Some(_) => continue,
        };
        let number = if fate == Fate::Removed { old } else { new };
        lines.push(Line {
            fate,
            number,
            words: words.replace('\t', "    "),
            apart: std::mem::take(&mut apart),
        });
        old += usize::from(fate != Fate::Added);
        new += usize::from(fate != Fate::Removed);
    }
    lines
}

/// `-12,3` or `+12` is a range that starts at line 12.
fn start(range: &str) -> Option<usize> {
    range.trim_start_matches(['-', '+']).split(',').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use ez_protocol::{ChangedFile, FileDiff, FileKind};

    use super::{Diff, Fate};

    fn diff(diff: &str) -> Diff {
        Diff::from(FileDiff {
            file: ChangedFile {
                path: "src/retry.rs".to_owned(),
                kind: FileKind::Modified,
                added: 0,
                removed: 0,
            },
            diff: diff.to_owned(),
            changed_outside: false,
        })
    }

    #[test]
    fn every_line_has_its_number_and_a_gap_is_known() {
        let diff =
            diff("@@ -4,3 +4,3 @@\n a\n-b\n+\tc\n d\n@@ -40 +40,2 @@\n e\n+--- f\n\\ No newline at end of file\n");
        let lines = diff.lines.unwrap_or_default();
        let said: Vec<_> = lines
            .iter()
            .map(|line| (line.fate, line.number, line.words.as_str(), line.apart))
            .collect();
        assert_eq!(
            said,
            [
                (Fate::Kept, 4, "a", false),
                (Fate::Removed, 5, "b", false),
                (Fate::Added, 5, "    c", false),
                (Fate::Kept, 6, "d", false),
                (Fate::Kept, 40, "e", true),
                (Fate::Added, 41, "--- f", false),
            ]
        );
        assert_eq!(diff.wide, 5.0);
    }

    #[test]
    fn a_file_that_is_not_text_has_no_lines() {
        assert_eq!(diff("a binary file").lines, None);
        assert_eq!(diff("").lines, Some(Vec::new()));
    }
}
