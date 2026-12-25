//! Text from a model or a file, made safe to show: nothing in it is hidden or drives the terminal.

/// Writes out characters a reader could not see, or that would act on the terminal, as `\u{…}`.
pub fn visible_text(text: &str) -> String {
    if !text.contains(is_hidden) {
        return text.to_owned();
    }
    let mut shown = String::with_capacity(text.len() + 16);
    for ch in text.chars() {
        if is_hidden(ch) {
            shown.extend(ch.escape_unicode());
        } else {
            shown.push(ch);
        }
    }
    shown
}

/// True for control characters and the ones that reorder text or take no room. Joiners stay: scripts and emoji need them.
pub fn is_hidden(ch: char) -> bool {
    (ch.is_control() && !matches!(ch, '\n' | '\t'))
        || matches!(ch, '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

#[cfg(test)]
mod tests {
    use super::visible_text;

    #[test]
    fn what_hides_is_written_out() {
        assert_eq!(visible_text("a\u{1b}]52;c;eA==\u{7}b"), "a\\u{1b}]52;c;eA==\\u{7}b");
        assert_eq!(visible_text("rm \u{202e}txt.a"), "rm \\u{202e}txt.a");
        assert_eq!(visible_text("a\u{200b}b\rc"), "a\\u{200b}b\\u{d}c");
    }

    #[test]
    fn plain_text_stays_as_it_is() {
        for text in ["one\n\ttwo", "日本語 · é", "\u{1f469}\u{200d}\u{1f4bb}"] {
            assert_eq!(visible_text(text), text);
        }
    }
}
