//! Reads a unified diff into rows that carry the file's own line numbers.

/// One row of a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffRow {
    /// Where a hunk starts, as its header says.
    Hunk(String),
    /// One line of a file.
    Line(DiffLine),
}

/// One line of a file inside a hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    /// `+`, `-` or a space.
    pub sign: char,
    /// Its number in the old file, unless it was added.
    pub old: Option<usize>,
    /// Its number in the new file, unless it was removed.
    pub new: Option<usize>,
    /// The line without its sign.
    pub text: String,
}

/// Every row of a diff. File headers are skipped.
pub fn diff_rows(diff: &str) -> Vec<DiffRow> {
    let (mut old, mut new) = (None, None);
    let mut rows = Vec::new();
    // Between files the lines are headers. Inside a hunk `--- x` is a removed line that began with `-- x`.
    let mut in_hunk = !diff.contains("@@ ");
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ ") {
            let mut starts = header.split_whitespace().map(start_line);
            (old, new) = (starts.next().flatten(), starts.next().flatten());
            rows.push(DiffRow::Hunk(line.to_owned()));
            in_hunk = true;
            continue;
        }
        if line.starts_with("diff --git ") {
            in_hunk = false;
        }
        if !in_hunk || line.starts_with("\\ ") {
            continue;
        }
        let (sign, text) = match line.chars().next() {
            Some(sign @ ('+' | '-' | ' ')) => (sign, &line[1..]),
            _ => (' ', line),
        };
        rows.push(DiffRow::Line(DiffLine {
            sign,
            old: old.filter(|_| sign != '+'),
            new: new.filter(|_| sign != '-'),
            text: text.replace('\t', "    "),
        }));
        if sign != '+' {
            old = old.map(|number| number + 1);
        }
        if sign != '-' {
            new = new.map(|number| number + 1);
        }
    }
    rows
}

/// `-12,3` or `+12` is a range that starts at line 12.
fn start_line(range: &str) -> Option<usize> {
    range.trim_start_matches(['-', '+']).split(',').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{DiffLine, DiffRow, diff_rows};

    fn line(sign: char, old: Option<usize>, new: Option<usize>, text: &str) -> DiffRow {
        DiffRow::Line(DiffLine {
            sign,
            old,
            new,
            text: text.to_owned(),
        })
    }

    #[test]
    fn numbers_follow_both_files() {
        let diff = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -38,3 +38,4 @@\n keep\n-old\n+new\n+more\n last\n\\ No newline at end of file";
        assert_eq!(
            diff_rows(diff),
            [
                DiffRow::Hunk("@@ -38,3 +38,4 @@".to_owned()),
                line(' ', Some(38), Some(38), "keep"),
                line('-', Some(39), None, "old"),
                line('+', None, Some(39), "new"),
                line('+', None, Some(40), "more"),
                line(' ', Some(40), Some(41), "last"),
            ]
        );
    }

    #[test]
    fn a_removed_comment_is_not_a_file_header() {
        let rows = diff_rows("@@ -1,2 +1,1 @@\n--- drop table\n++++ x");
        assert_eq!(rows[1], line('-', Some(1), None, "-- drop table"));
        assert_eq!(rows[2], line('+', None, Some(1), "+++ x"));
    }

    #[test]
    fn lines_without_a_hunk_have_no_numbers() {
        assert_eq!(
            diff_rows("+a\n-b"),
            [line('+', None, None, "a"), line('-', None, None, "b")]
        );
    }
}
