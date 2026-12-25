//! Reads what the shell fills in: variables, the output of commands and choices in braces.
//!
//! What they stand for is unknown. The commands inside them are kept, since they run.

use crate::command_parts::{BREAKS, End, Reader, nested_parts, trimmed};
use crate::command_words::UNKNOWN;

/// What a pair of braces is, which decides how its quotes read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Braces {
    /// `${…}`
    Variable,
    /// `"${…}"`
    QuotedVariable,
    /// `{a,b}`
    Choice,
}

impl Reader<'_> {
    /// Marks what only the shell knows. No allow rule covers a command with such a mark.
    pub(crate) fn unknown(&mut self) {
        self.found.hides_more = true;
        self.push(UNKNOWN);
    }

    /// Reads `(…)` after a `$` or `<`: commands of their own, whose output stands in this one.
    pub(crate) fn substitution(&mut self) {
        self.unknown();
        self.chars.next();
        self.counts |= self.chars.peek() == Some(&'(');
        let inner = self.enter(|reader| reader.read(End::Bracket));
        self.found.inner.extend(trimmed(inner));
    }

    /// True after `name=`. A `=` on its own runs what is in the bracket, in zsh.
    pub(crate) fn is_list(&self) -> bool {
        let word = self
            .parts
            .last()
            .and_then(|part| part.rsplit(char::is_whitespace).next());
        word.is_some_and(|word| word.len() > 1 && word.ends_with('='))
    }

    /// Reads the `(…)` of `name=(…)`. Its words are no commands, but the substitutions in it are.
    pub(crate) fn list(&mut self) {
        self.unknown();
        self.enter(|reader| reader.read(End::Bracket));
    }

    /// Reads something nested, and returns the parts it had. Too deep, what is left is not understood.
    fn enter(&mut self, read: impl FnOnce(&mut Self)) -> Vec<String> {
        if self.depth == 0 {
            self.found.lost = true;
            return Vec::new();
        }
        self.depth -= 1;
        let outer = std::mem::replace(&mut self.parts, vec![String::new()]);
        let cases = (std::mem::take(&mut self.cases), std::mem::take(&mut self.case_brackets));
        let awaited = std::mem::take(&mut self.awaited);
        self.word_starts = true;
        read(self);
        // One that a bracket opened and did not wait for.
        self.found.lost |= !self.awaited.is_empty();
        (self.cases, self.case_brackets) = cases;
        self.awaited = awaited;
        self.depth += 1;
        std::mem::replace(&mut self.parts, outer)
    }

    pub(crate) fn backticks(&mut self) {
        self.unknown();
        let mut text = String::new();
        loop {
            match self.chars.next() {
                Some('`') => break,
                Some('\\') => {
                    if let Some(next) = self.chars.next() {
                        if !matches!(next, '`' | '\\' | '$') {
                            text.push('\\');
                        }
                        text.push(next);
                    }
                }
                Some(ch) => text.push(ch),
                None => {
                    self.found.lost = true;
                    break;
                }
            }
        }
        if self.depth == 0 {
            self.found.lost = true;
            return;
        }
        let inside = nested_parts(&text, self.depth - 1);
        self.found.inner.extend(inside.parts);
        self.found.inner.extend(inside.inner);
        self.found.fed.extend(inside.fed);
        self.found.lost |= inside.lost;
        self.found.pipes |= inside.pipes;
    }

    /// Reads what a `{` opens: a group of commands, a choice such as `{a,b}`, or nothing but itself.
    pub(crate) fn open_brace(&mut self) {
        if self.chars.peek().is_none_or(|ch| ch.is_whitespace()) {
            return self.split();
        }
        let word = || self.chars.clone().take_while(|ch| !BREAKS.contains(*ch));
        let mut pairs = word().zip(word().skip(1));
        if word().any(|ch| ",\"'\\$`".contains(ch)) || pairs.any(|pair| pair == ('.', '.')) {
            self.unknown();
            self.braces(Braces::Choice);
        } else {
            self.found.hides_more = true;
            self.push('{');
        }
    }

    /// Reads to the `}`. Of what is inside, only the commands in substitutions matter.
    fn braces(&mut self, kind: Braces) {
        self.enter(|reader| {
            loop {
                // A space outside quotes ends a word, so this was no choice and commands may follow.
                if kind == Braces::Choice && reader.chars.peek().is_none_or(|ch| BREAKS.contains(*ch)) {
                    return;
                }
                let Some(ch) = reader.chars.next() else {
                    reader.found.lost = true;
                    return;
                };
                match ch {
                    '}' => return,
                    '{' if kind == Braces::Choice => reader.braces(kind),
                    '\\' => reader.escaped(),
                    '\'' if kind != Braces::QuotedVariable => reader.single_quoted(),
                    '"' => reader.double_quoted(),
                    '`' => reader.backticks(),
                    '$' => reader.dollar_in_quotes(),
                    _ => {}
                }
            }
        });
    }

    pub(crate) fn dollar_in_quotes(&mut self) {
        match self.chars.peek() {
            Some('(') => self.substitution(),
            Some('{') => {
                self.chars.next();
                self.unknown();
                self.braces(Braces::QuotedVariable);
            }
            _ => self.push('$'),
        }
    }

    pub(crate) fn dollar(&mut self) {
        match self.chars.peek() {
            Some('(') => self.substitution(),
            Some('{') => {
                self.chars.next();
                self.unknown();
                self.braces(Braces::Variable);
            }
            Some('\'') => {
                // `$'…'` spells characters out, so what it says is not what is written.
                self.found.hides_more = true;
                self.push('$');
                self.chars.next();
                self.push('\'');
                while let Some(ch) = self.chars.next() {
                    if ch == '\\' {
                        self.escaped();
                        continue;
                    }
                    self.push(ch);
                    if ch == '\'' {
                        return;
                    }
                }
                self.unclosed();
            }
            _ => self.push('$'),
        }
    }
}
