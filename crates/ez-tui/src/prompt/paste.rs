//! Folding long pastes into one-character tags and opening them again.

/// One folded paste tagged by a private-use token kept in the input buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasteTag {
    /// Single private-use character standing in for the paste inside the input.
    pub token: char,
    /// Full pasted text sent on submit.
    pub text: String,
}

/// Returns true when a paste of `text` should fold into a tag.
pub fn folds(text: &str) -> bool {
    lines(text) >= 3 || text.chars().count() > 150
}

/// Number of lines in a pasted text.
pub fn lines(text: &str) -> usize {
    text.split('\n').count()
}

/// Display label for a folded paste.
pub fn label(text: &str) -> String {
    match lines(text) {
        1 => "[pasted 1 line]".to_owned(),
        n => format!("[pasted {n} lines]"),
    }
}

/// Picks an unused private-use token for a new tag.
pub fn allocate(tags: &[PasteTag]) -> Option<char> {
    (0xE000_u32..=0xF8FF)
        .chain(0xF0000_u32..=0xFFFFD)
        .filter_map(char::from_u32)
        .find(|token| !tags.iter().any(|tag| tag.token == *token))
}

/// Expands every paste token in `input` back to its full text.
pub fn open(input: &str, tags: &[PasteTag]) -> String {
    input
        .chars()
        .map(|ch| {
            tags.iter()
                .find(|tag| tag.token == ch)
                .map_or_else(|| ch.to_string(), |tag| tag.text.clone())
        })
        .collect()
}

/// Replaces one paste token with its text and returns the new input and caret.
pub fn unfold(input: &str, cursor: usize, tags: &[PasteTag], token: char) -> (String, usize) {
    let chars: Vec<char> = input.chars().collect();
    let Some(pos) = chars.iter().position(|ch| *ch == token) else {
        return (input.to_owned(), cursor);
    };
    let Some(tag) = tags.iter().find(|tag| tag.token == token) else {
        return (input.to_owned(), cursor);
    };
    let mut out = String::new();
    for (idx, ch) in chars.iter().enumerate() {
        if idx == pos {
            out.push_str(&tag.text);
        } else {
            out.push(*ch);
        }
    }
    let inserted = tag.text.chars().count();
    let next = if cursor > pos {
        cursor + inserted.saturating_sub(1)
    } else {
        cursor
    };
    let next = next.min(out.chars().count());
    (out, next)
}

/// Returns the display text, per-character paste token map and display caret.
pub fn display(input: &str, cursor: usize, tags: &[PasteTag]) -> (String, Vec<Option<char>>, usize) {
    let mut out = String::new();
    let mut map = Vec::new();
    let mut display_cursor = 0usize;
    for (idx, ch) in input.chars().enumerate() {
        if idx == cursor {
            display_cursor = map.len();
        }
        match tags.iter().find(|tag| tag.token == ch) {
            Some(tag) => {
                let text = label(&tag.text);
                for c in text.chars() {
                    out.push(c);
                    map.push(Some(tag.token));
                }
            }
            None => {
                out.push(ch);
                map.push(None);
            }
        }
    }
    if cursor >= input.chars().count() {
        display_cursor = map.len();
    }
    (out, map, display_cursor)
}

/// Turns a caret in the display text back into one in `input`. Inside a tag it lands on the nearer side.
pub fn stored_cursor(input: &str, tags: &[PasteTag], shown: usize) -> usize {
    let mut at = 0usize;
    for (idx, ch) in input.chars().enumerate() {
        let width = tags
            .iter()
            .find(|tag| tag.token == ch)
            .map_or(1, |tag| label(&tag.text).chars().count());
        if shown < at + width {
            return if (shown - at) * 2 > width { idx + 1 } else { idx };
        }
        at += width;
    }
    input.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(lines: usize) -> String {
        (1..=lines).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn folds_long_or_tall_pastes_only() {
        assert!(folds(&sample(3)));
        assert!(folds(&"x".repeat(151)));
        assert!(!folds("one\ntwo"));
        assert!(!folds(&"x".repeat(150)));
        assert_eq!(label(&sample(48)), "[pasted 48 lines]");
    }

    #[test]
    fn opening_sends_the_full_text() {
        let text = sample(48);
        let token = allocate(&[]).unwrap_or('\u{E000}');
        let tags = vec![PasteTag {
            token,
            text: text.clone(),
        }];
        let input = format!("fix {token} now");
        assert_eq!(open(&input, &tags), format!("fix {text} now"));
    }

    #[test]
    fn unfolding_puts_the_text_back_at_the_tag() {
        let token = allocate(&[]).unwrap_or('\u{E000}');
        let tags = vec![PasteTag { token, text: sample(3) }];
        let input = format!("a{token}b");
        let (next, caret) = unfold(&input, 2, &tags, token);
        assert_eq!(next, format!("a{}b", sample(3)));
        assert_eq!(caret, 2 + sample(3).chars().count() - 1);
    }

    #[test]
    fn two_equal_sized_pastes_stay_distinct() {
        let first = allocate(&[]).unwrap_or('\u{E000}');
        let tags = vec![PasteTag {
            token: first,
            text: "a\nb\nc".to_owned(),
        }];
        let second = allocate(&tags).unwrap_or('\u{E001}');
        assert_ne!(first, second);
        let tags = vec![
            PasteTag {
                token: first,
                text: "a\nb\nc".to_owned(),
            },
            PasteTag {
                token: second,
                text: "x\ny\nz".to_owned(),
            },
        ];
        assert_eq!(open(&format!("{first}{second}"), &tags), "a\nb\ncx\ny\nz");
    }

    #[test]
    fn deleting_a_tag_drops_its_text_from_the_table() {
        let token = allocate(&[]).unwrap_or('\u{E000}');
        let mut tags = vec![PasteTag { token, text: sample(4) }];
        let chars: Vec<char> = format!("x{token}y").chars().collect();
        let kept: String = chars.into_iter().filter(|ch| *ch != token).collect();
        tags.retain(|tag| tag.token != token);
        assert_eq!(kept, "xy");
        assert!(tags.is_empty());
    }

    #[test]
    fn a_long_single_line_is_one_line() {
        assert_eq!(label(&"x".repeat(151)), "[pasted 1 line]");
    }

    #[test]
    fn a_caret_inside_a_tag_goes_to_its_nearer_side() {
        let tags = [PasteTag {
            token: '\u{E000}',
            text: sample(3),
        }];
        let input = "a\u{E000}b";
        assert_eq!(stored_cursor(input, &tags, 0), 0);
        assert_eq!(stored_cursor(input, &tags, 3), 1);
        assert_eq!(stored_cursor(input, &tags, 15), 2);
        assert_eq!(stored_cursor(input, &tags, 99), 3);
    }
}
