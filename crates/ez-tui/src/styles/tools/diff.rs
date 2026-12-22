//! Reads a unified diff into rows that carry the file's own line numbers.

/// One row of a diff.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Row {
    /// `+`, `-` or a space.
    pub sign: char,
    /// Line number in the new file, or in the old one for a removed line.
    pub number: Option<usize>,
    /// The line without its sign.
    pub text: String,
}

/// Rows of every hunk; file headers and hunk headers are read, not shown.
pub(super) fn rows(diff: &str) -> Vec<Row> {
    let (mut old, mut new) = (None, None);
    let mut rows = Vec::new();
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ ") {
            let mut starts = header.split_whitespace().map(start_line);
            (old, new) = (starts.next().flatten(), starts.next().flatten());
            continue;
        }
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        let (sign, text) = match line.chars().next() {
            Some('+') => ('+', &line[1..]),
            Some('-') => ('-', &line[1..]),
            Some(' ') => (' ', &line[1..]),
            _ => (' ', line),
        };
        let number = if sign == '-' { old } else { new };
        if sign != '+' {
            old = old.map(|n| n + 1);
        }
        if sign != '-' {
            new = new.map(|n| n + 1);
        }
        rows.push(Row {
            sign,
            number,
            text: text.to_owned(),
        });
    }
    rows
}

/// `-12,3` or `+12` is a range that starts at line 12.
fn start_line(range: &str) -> Option<usize> {
    range.get(1..)?.split(',').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::rows;

    #[test]
    fn numbers_come_from_the_hunk_header() {
        let got: Vec<(char, Option<usize>, String)> =
            rows("--- a/x\n+++ b/x\n@@ -38,3 +38,4 @@\n keep\n-old\n+new\n+more\n last")
                .into_iter()
                .map(|row| (row.sign, row.number, row.text))
                .collect();
        let want = [
            (' ', Some(38), "keep"),
            ('-', Some(39), "old"),
            ('+', Some(39), "new"),
            ('+', Some(40), "more"),
            (' ', Some(41), "last"),
        ];
        assert_eq!(got, want.map(|(sign, n, text)| (sign, n, text.to_owned())));
    }

    #[test]
    fn a_diff_without_a_header_has_no_numbers() {
        assert!(rows("+a\n-b").iter().all(|row| row.number.is_none()));
    }
}
