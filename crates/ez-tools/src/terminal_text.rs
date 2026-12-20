//! Bounded terminal output, cleaned into the plain text a model reads.

use std::collections::VecDeque;

/// How many bytes the start and the end of the output each keep.
const KEEP: usize = 4 * 1024 * 1024;

/// What a command printed, keeping its first and last 4 MB however much it prints.
pub(crate) struct TerminalText {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    dropped: u64,
}

impl TerminalText {
    /// An empty buffer.
    pub(crate) fn new() -> Self {
        Self {
            head: Vec::new(),
            tail: VecDeque::new(),
            dropped: 0,
        }
    }

    /// Adds what one read from the terminal returned.
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        self.tail.extend(bytes);
        while self.head.len() < KEEP && self.tail.len() > KEEP {
            let take = (KEEP - self.head.len()).min(self.tail.len() - KEEP);
            self.head.extend(self.tail.drain(..take));
        }
        if self.tail.len() > KEEP {
            let excess = self.tail.len() - KEEP;
            self.tail.drain(..excess);
            self.dropped += excess as u64;
        }
    }

    /// Everything kept, as plain text, saying how many bytes went missing in the middle.
    pub(crate) fn text(&mut self) -> String {
        if self.dropped == 0 {
            return clean(self.tail.make_contiguous());
        }
        let head = clean(&self.head);
        let mut text = String::with_capacity(head.len() + self.tail.len() + 40);
        text.push_str(&head);
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&format!("[{} bytes dropped]\n", self.dropped));
        text.push_str(&clean(self.tail.make_contiguous()));
        text
    }
}

/// Where the text stands inside the escape sequence it may be in.
#[derive(Clone, Copy)]
enum Escape {
    /// Not in one.
    None,
    /// Just after ESC, before the byte that names the sequence.
    Start,
    /// Inside a control sequence, until its final byte.
    Control,
    /// Inside a string sequence, until BEL or the string terminator.
    Text,
    /// A sequence that takes exactly one more byte, such as a character set.
    Single,
}

/// Turns bytes a terminal printed into text, with no escape sequences or control characters.
fn clean(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut line = String::new();
    let decoded = String::from_utf8_lossy(bytes);
    let mut printed = decoded.chars().peekable();
    let mut escape = Escape::None;
    while let Some(ch) = printed.next() {
        match escape {
            Escape::None if ch == '\u{1b}' => escape = Escape::Start,
            Escape::None if ch == '\r' => match printed.peek() {
                Some('\n') => {
                    printed.next();
                    out.push_str(&line);
                    out.push('\n');
                    line.clear();
                }
                // A carriage return on its own rewrites the line, as a progress bar does.
                _ => line.clear(),
            },
            Escape::None if ch == '\n' => {
                out.push_str(&line);
                out.push('\n');
                line.clear();
            }
            Escape::None => match ch {
                '\t' => line.push('\t'),
                ch if ch.is_control() => {}
                ch => line.push(ch),
            },
            Escape::Start => escape = begin(ch),
            Escape::Control if ('\u{40}'..='\u{7e}').contains(&ch) => escape = Escape::None,
            Escape::Control => {}
            Escape::Text if ch == '\u{7}' => escape = Escape::None,
            Escape::Text if ch == '\u{1b}' && printed.peek() == Some(&'\\') => {
                printed.next();
                escape = Escape::None;
            }
            Escape::Text => {}
            Escape::Single => escape = Escape::None,
        }
    }
    out.push_str(&line);
    out
}

/// The escape sequence a byte after ESC opens, or none when it takes no more.
fn begin(ch: char) -> Escape {
    match ch {
        '[' => Escape::Control,
        ']' | 'P' | 'X' | '^' | '_' => Escape::Text,
        '(' | ')' | '*' | '+' | '-' | '.' | '/' | '#' | '%' => Escape::Single,
        _ => Escape::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_sequences_are_removed() {
        assert_eq!(clean(b"\x1b[31mred\x1b[0m"), "red");
        assert_eq!(clean(b"\x1b]0;a title\x07ok"), "ok");
        assert_eq!(clean(b"\x1b]0;title\x1b\\ok"), "ok");
        assert_eq!(clean(b"\x1b(Bok"), "ok");
        assert_eq!(clean(b"\x1b[?25lthere"), "there");
    }

    #[test]
    fn control_characters_and_invalid_text_are_removed() {
        assert_eq!(clean(b"a\0\x07b\x08c\x7f"), "abc");
        assert_eq!(clean(b"ok \xff"), "ok \u{fffd}");
        assert_eq!(clean(b"a\there"), "a\there");
    }

    #[test]
    fn a_carriage_return_line_end_is_a_line_feed() {
        assert_eq!(clean(b"a\r\nb\r\n"), "a\nb\n");
    }

    #[test]
    fn a_rewritten_line_keeps_only_its_last_text() {
        assert_eq!(clean(b"10%\r50%\r100%\ndone\n"), "100%\ndone\n");
        assert_eq!(clean(b"working\rdone"), "done");
    }

    #[test]
    fn an_empty_buffer_is_empty_text() {
        assert_eq!(TerminalText::new().text(), "");
    }

    #[test]
    fn the_first_and_last_four_megabytes_are_kept() {
        let mut text = TerminalText::new();
        text.push(&vec![b'a'; KEEP]);
        text.push(&vec![b'b'; 2 * KEEP]);
        text.push(&vec![b'c'; KEEP]);
        let kept = text.text();
        assert!(kept.starts_with('a'), "the start of the output is gone");
        assert!(kept.ends_with('c'), "the end of the output is gone");
        assert!(kept.contains("[8388608 bytes dropped]"), "no note of what went missing");
        assert!(kept.len() < 8 * KEEP + 40, "{} bytes are not bounded", kept.len());
    }
}
