//! An answer while it is written: only its end is read again when it grows.

use ez_client::reading::settled;

use crate::session::Block;
use crate::words::blocks;

/// The text of an answer so far, and how much of it has been read for good.
#[derive(Debug, Clone, Default)]
pub(super) struct Writing {
    text: String,
    grew: bool,
    /// The bytes that are read for good, and the blocks they gave.
    read: (usize, usize),
}

impl Writing {
    pub(super) fn push(&mut self, piece: &str) {
        self.text.push_str(piece);
        self.grew = true;
    }

    /// Brings `answer` up to date, when the text has grown since the last time.
    pub(super) fn read(&mut self, answer: &mut Vec<Block>) {
        if !std::mem::take(&mut self.grew) {
            return;
        }
        let (from, kept) = self.read;
        let rest = &self.text[from..];
        answer.truncate(kept);
        answer.extend(blocks(rest));
        let done = &rest[..settled(rest)];
        let known = blocks(done);
        // A list goes on after a blank line, so it is not known to be whole.
        if !done.is_empty() && !matches!(known.last(), Some(Block::List(_))) {
            self.read = (from + done.len(), kept + known.len());
        }
    }

    /// Reads all of it once more, now that nothing comes any more.
    pub(super) fn finish(self, answer: &mut Vec<Block>) {
        *answer = blocks(&self.text);
    }
}

#[cfg(test)]
mod tests {
    use super::Writing;
    use crate::words::blocks;

    const ANSWER: &str = "## One\n\nWords **that** go\non.\n\n- a\n- b\n\n- c\n\nMore.\n\n```rust\nlet a = 1;\n\nlet b = 2;\n```\n\n\
        | a | b |\n|---|---|\n| 1 | 2 |\n\n> said\n\n1. one\n2. two\n\n---\n\n~~~\n```\n\n~~~\nEnd";

    #[test]
    fn read_in_pieces_it_is_what_it_is_as_a_whole() {
        for size in [1, 3, 7, 40] {
            let (mut writing, mut answer, mut so_far) = (Writing::default(), Vec::new(), String::new());
            let letters: Vec<char> = ANSWER.chars().collect();
            for piece in letters.chunks(size) {
                let piece: String = piece.iter().collect();
                so_far.push_str(&piece);
                writing.push(&piece);
                writing.read(&mut answer);
                assert_eq!(answer, blocks(&so_far), "after {so_far:?}");
            }
            assert!(writing.read.0 > ANSWER.len() / 2, "most of it is read once");
        }
    }
}
