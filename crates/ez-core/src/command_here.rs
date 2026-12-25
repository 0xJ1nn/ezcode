//! Reads here-documents: `<<WORD`, and the lines below it up to that word.

use crate::command_parts::Reader;
use crate::command_words::filled_in;

/// A here-document whose text comes below the line that opened it.
pub(crate) struct Awaited {
    /// The word that ends it.
    word: String,
    /// `<<-` takes the tabs in front of every line off.
    strips_tabs: bool,
    /// With quotes on the word, the shell leaves the text as it is.
    is_literal: bool,
}

impl Reader<'_> {
    /// Reads `<<WORD`. The text it feeds to the command may be a script, so a rule never covers it.
    pub(crate) fn here_document(&mut self) {
        self.chars.next();
        self.found.hides_more = true;
        if self.chars.next_if_eq(&'<').is_some() {
            "<<<".chars().for_each(|ch| self.push(ch));
            return;
        }
        // `a[1<<2]=x` shifts too. Taking the lines below for text would pass over commands.
        self.found.lost |= self.counts || self.parts.last().is_some_and(|part| part.contains('['));
        let strips_tabs = self.chars.next_if_eq(&'-').is_some();
        while self.chars.next_if(|ch| matches!(ch, ' ' | '\t')).is_some() {}
        let (mut word, mut is_literal, mut quote) = (String::new(), false, None);
        while let Some(ch) = self
            .chars
            .next_if(|ch| quote.is_some() || (!ch.is_whitespace() && !";&|()<>".contains(*ch)))
        {
            match (quote, ch) {
                (Some(open), ch) if open == ch => quote = None,
                (None, '\'' | '"') => (quote, is_literal) = (Some(ch), true),
                (None | Some('"'), '\\') => {
                    is_literal = true;
                    word.extend(self.chars.next());
                }
                (_, ch) => word.push(ch),
            }
        }
        self.found.lost |= quote.is_some() || (word.is_empty() && !is_literal);
        self.awaited.push(Awaited {
            word,
            strips_tabs,
            is_literal,
        });
    }

    /// Reads the texts of the here-documents the line above opened.
    pub(crate) fn here_bodies(&mut self) {
        for awaited in std::mem::take(&mut self.awaited) {
            let (mut text, mut goes_on, mut closed) = (String::new(), false, false);
            while !closed && self.chars.peek().is_some() {
                let mut line = String::new();
                while let Some(ch) = self.chars.next_if(|ch| *ch != '\n') {
                    line.push(ch);
                }
                self.chars.next();
                let line = if awaited.strips_tabs {
                    line.trim_start_matches('\t')
                } else {
                    line.as_str()
                };
                closed = !goes_on && line == awaited.word;
                if !closed {
                    text.push_str(line);
                    text.push('\n');
                    let slashes = line.chars().rev().take_while(|ch| *ch == '\\').count();
                    goes_on = !awaited.is_literal && slashes % 2 == 1;
                }
            }
            self.found.lost |= !closed;
            let text = if awaited.is_literal { text } else { self.fill(&text) };
            self.found.fed.push(text);
            self.split();
        }
    }

    /// The text as the command gets it. What it substitutes runs, whoever reads the text.
    fn fill(&mut self, text: &str) -> String {
        if self.depth == 0 {
            self.found.lost = true;
            return String::new();
        }
        let mut reader = Reader::new(text, self.depth - 1);
        while let Some(ch) = reader.chars.next() {
            match ch {
                '\\' => reader.escaped(),
                '`' => reader.backticks(),
                '$' => reader.dollar_in_quotes(),
                _ => reader.push(ch),
            }
        }
        self.found.inner.append(&mut reader.found.inner);
        self.found.fed.append(&mut reader.found.fed);
        self.found.lost |= reader.found.lost;
        self.found.pipes |= reader.found.pipes;
        filled_in(&reader.parts.concat())
    }
}
