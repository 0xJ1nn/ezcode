//! Reads the head of a `SKILL.md`: the lines between two `---`.
//!
//! It knows the part of YAML such heads use: `key: value`, quotes, and text over several lines. What it does not
//! know it skips, because a head may hold keys of other tools.

/// What the head says that matters here.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// What it is called.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// Only the user may open it.
    pub user_only: bool,
}

/// Splits a file into its head and the text below. `None` when there is no head.
pub fn split(text: &str) -> Option<(Head, &str)> {
    let text = text.trim_start_matches('\u{feff}');
    let rest = text.strip_prefix("---")?;
    let rest = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix('\n'))?;
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Some((read(&rest[..at]), &rest[at + line.len()..]));
        }
        at += line.len();
    }
    None
}

fn read(head: &str) -> Head {
    let mut found = Head::default();
    let mut lines = head.lines().peekable();
    while let Some(line) = lines.next() {
        // Deeper lines belong to a key that was skipped.
        let Some((key, value)) = line
            .split_once(':')
            .filter(|_| !line.starts_with([' ', '\t', '#', '-']))
        else {
            continue;
        };
        let mut parts = vec![value.trim().to_owned()];
        while let Some(more) = lines.next_if(|line| line.starts_with([' ', '\t']) || line.trim().is_empty()) {
            parts.push(more.trim().to_owned());
        }
        let value = join(&parts);
        match key.trim() {
            "name" => found.name = value,
            "description" => found.description = value,
            "disable-model-invocation" => found.user_only = value == "true",
            _ => {}
        }
    }
    found
}

/// One value from its lines, on one line: `>` and `|` start text below, quotes come off.
fn join(parts: &[String]) -> String {
    let marks_a_block = |first: &str| matches!(first.trim_end_matches(['+', '-']), ">" | "|");
    let parts = match parts.split_first() {
        Some((first, rest)) if marks_a_block(first) => rest,
        _ => parts,
    };
    let text = parts
        .iter()
        .filter(|part| !part.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    for quote in ['"', '\''] {
        let inner = text.strip_prefix(quote).and_then(|text| text.strip_suffix(quote));
        if let Some(inner) = inner {
            return if quote == '"' {
                inner.replace("\\\"", "\"").replace("\\n", " ")
            } else {
                inner.replace("''", "'")
            };
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{Head, split};

    fn head(text: &str) -> Option<Head> {
        split(text).map(|(head, _)| head)
    }

    #[test]
    fn heads_as_people_write_them_are_read() {
        let plain = "---\nname: release\ndescription: Ship a version: tag, notes, upload.\nlicense: MIT\n---\nBody";
        let found = head(plain).unwrap_or_default();
        assert_eq!((found.name.as_str(), found.user_only), ("release", false));
        assert_eq!(found.description, "Ship a version: tag, notes, upload.");
        assert_eq!(split(plain).map(|(_, body)| body), Some("Body"));
        let folded = "---\r\nname: 'it''s'\r\ndescription: >-\r\n  First line\r\n  second line.\r\n\r\nmetadata:\r\n  name: other\r\ndisable-model-invocation: true\r\n---\r\n";
        let found = head(folded).unwrap_or_default();
        assert_eq!((found.name.as_str(), found.user_only), ("it's", true));
        assert_eq!(found.description, "First line second line.");
        let quoted = "---\nname: a\ndescription: \"Say \\\"hi\\\"\n  twice\"\n---\n";
        assert_eq!(head(quoted).unwrap_or_default().description, "Say \"hi\" twice");
    }

    #[test]
    fn a_file_without_a_head_has_none() {
        for text in ["", "# Title", "---\nname: a\n", "--- \n"] {
            assert_eq!(head(text), None, "{text:?}");
        }
    }
}
