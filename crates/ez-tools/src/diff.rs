//! What changed between two versions of a text.

use similar::{ChangeTag, TextDiff};

/// Unchanged lines shown around each change.
const CONTEXT_LINES: usize = 3;

/// The changes as unified diff hunks, without file headers.
pub fn unified_diff(before: &str, after: &str) -> String {
    let changes = TextDiff::from_lines(before, after);
    let mut unified = changes.unified_diff();
    unified.context_radius(CONTEXT_LINES);
    unified.to_string().trim_end_matches('\n').to_owned()
}

/// How many lines were added and removed.
pub fn line_changes(before: &str, after: &str) -> (usize, usize) {
    let changes = TextDiff::from_lines(before, after);
    let count = |tag| changes.iter_all_changes().filter(|change| change.tag() == tag).count();
    (count(ChangeTag::Insert), count(ChangeTag::Delete))
}

#[cfg(test)]
mod tests {
    use super::{line_changes, unified_diff};

    #[test]
    fn counts_and_hunks_agree() {
        let (before, after) = ("a\nb\nc\n", "a\nB\nc\nd\n");
        assert_eq!(line_changes(before, after), (2, 1));
        assert_eq!(unified_diff(before, after), "@@ -1,3 +1,4 @@\n a\n-b\n+B\n c\n+d");
        assert_eq!(line_changes("", "x\n"), (1, 0));
    }
}
