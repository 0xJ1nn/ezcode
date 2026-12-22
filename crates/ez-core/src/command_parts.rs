//! Splits a shell command into the commands it would run, so a rule for one never covers another.

use std::iter::Peekable;
use std::str::Chars;

/// What ends a word in a shell. A carriage return does not.
const BREAKS: &str = " \t\n;&|()";

/// The separate commands inside a shell command line, and whether it hides more behind an expansion.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CommandParts {
    /// Each command, trimmed, in the order written. Those inside `$(…)`, backticks and brackets count.
    pub parts: Vec<String>,
    /// True when running it does something no part shows: an expansion, a here-document, a write to a file,
    /// or quotes that do not close.
    pub hides_more: bool,
}

/// Reads a command line the way a shell does: quotes, comments, expansions and here-documents.
pub(crate) fn command_parts(command: &str) -> CommandParts {
    let mut reader = Reader {
        chars: command.chars().peekable(),
        parts: vec![String::new()],
        hides_more: false,
        awaited: Vec::new(),
        word_starts: true,
    };
    reader.read();
    let parts = reader.parts.iter().map(|part| part.trim().to_owned());
    CommandParts {
        parts: parts.filter(|part| !part.is_empty()).collect(),
        hides_more: reader.hides_more,
    }
}

struct Reader<'a> {
    chars: Peekable<Chars<'a>>,
    parts: Vec<String>,
    hides_more: bool,
    /// The words that end the here-documents this line opened.
    awaited: Vec<String>,
    /// True where a `#` would begin a comment.
    word_starts: bool,
}

impl Reader<'_> {
    fn read(&mut self) {
        while let Some(ch) = self.chars.next() {
            match ch {
                // A line that goes on below is one line.
                '\\' if self.chars.next_if_eq(&'\n').is_some() => continue,
                '\\' => self.escaped(),
                '\'' => self.single_quoted(),
                '"' => self.double_quoted(),
                '`' => self.expansion(),
                '$' => self.dollar(),
                '#' if self.word_starts => while self.chars.next_if(|ch| *ch != '\n').is_some() {},
                '<' if self.chars.peek() == Some(&'<') => self.here_document(),
                '>' if self.writes_a_file() => {
                    self.hides_more = true;
                    self.push(ch);
                }
                '>' => self.drop_output_number(),
                '\n' => {
                    self.split();
                    self.here_bodies();
                }
                ';' | '&' | '|' | '(' | ')' | '{' | '}' => self.split(),
                _ => self.push(ch),
            }
            self.word_starts = BREAKS.contains(ch);
        }
    }

    fn push(&mut self, ch: char) {
        if let Some(last) = self.parts.last_mut() {
            last.push(ch);
        }
    }

    fn split(&mut self) {
        self.parts.push(String::new());
    }

    fn escaped(&mut self) {
        // A line that goes on below is one line.
        if self.chars.next_if_eq(&'\n').is_some() {
            return;
        }
        self.push('\\');
        if let Some(next) = self.chars.next() {
            self.push(next);
        }
    }

    fn expansion(&mut self) {
        self.hides_more = true;
        self.split();
    }

    fn single_quoted(&mut self) {
        self.push('\'');
        for ch in self.chars.by_ref() {
            if let Some(last) = self.parts.last_mut() {
                last.push(ch);
            }
            if ch == '\'' {
                return;
            }
        }
        self.hides_more = true;
    }

    /// Nothing separates in here, but an expansion still runs.
    fn double_quoted(&mut self) {
        self.push('"');
        while let Some(ch) = self.chars.next() {
            match ch {
                '\\' => self.escaped(),
                '`' => self.expansion(),
                '$' if self.chars.peek() == Some(&'(') => self.expansion(),
                _ => self.push(ch),
            }
            if ch == '"' {
                return;
            }
        }
        self.hides_more = true;
    }

    fn dollar(&mut self) {
        match self.chars.peek() {
            Some('(') => self.expansion(),
            Some('\'') => {
                // `$'…'` spells characters out, so what it says is not what is written.
                self.hides_more = true;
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
            }
            _ => self.push('$'),
        }
    }

    /// Reads past a redirect. Joining the two outputs, or throwing one away, writes nothing.
    fn writes_a_file(&mut self) -> bool {
        let chars = &mut self.chars;
        while chars.next_if(|ch| matches!(ch, '>' | '|')).is_some() {}
        if chars.next_if_eq(&'&').is_some() && chars.next_if(|ch| ch.is_ascii_digit() || *ch == '-').is_some() {
            return chars.peek().is_some_and(|ch| !BREAKS.contains(*ch));
        }
        while chars.next_if_eq(&' ').is_some() {}
        let mut target = String::new();
        while let Some(ch) = chars.next_if(|ch| !BREAKS.contains(*ch)) {
            target.push(ch);
        }
        target != "/dev/null"
    }

    /// Takes the `2` of a harmless `2>&1` off the command, which then reads as it does without it.
    fn drop_output_number(&mut self) {
        if let Some(last) = self.parts.last_mut() {
            let command = last.trim_end_matches(|ch: char| ch.is_ascii_digit());
            if command.is_empty() || command.ends_with(char::is_whitespace) {
                last.truncate(command.len());
            }
        }
    }

    /// Reads `<<WORD`. The text it feeds to the command may be a script, so a rule never covers it.
    fn here_document(&mut self) {
        self.chars.next();
        self.hides_more = true;
        if self.chars.next_if_eq(&'<').is_some() {
            return;
        }
        self.chars.next_if_eq(&'-');
        while self.chars.next_if_eq(&' ').is_some() {}
        let mut word = String::new();
        while let Some(ch) = self.chars.next_if(|ch| !ch.is_whitespace() && !";&|()<>".contains(*ch)) {
            if !matches!(ch, '\'' | '"' | '\\') {
                word.push(ch);
            }
        }
        self.awaited.push(word);
    }

    /// Reads the bodies of the here-documents the line above opened, each line as a command of its own.
    fn here_bodies(&mut self) {
        for word in std::mem::take(&mut self.awaited) {
            loop {
                let mut line = String::new();
                while let Some(ch) = self.chars.next_if(|ch| *ch != '\n') {
                    line.push(ch);
                }
                let ended = self.chars.next().is_none();
                if line.trim_start_matches('\t') == word {
                    break;
                }
                self.parts.extend(command_parts(&line).parts);
                if ended {
                    break;
                }
            }
            self.split();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::command_parts;

    fn parts(command: &str) -> (Vec<String>, bool) {
        let found = command_parts(command);
        (found.parts, found.hides_more)
    }

    #[test]
    fn joined_commands_come_apart() {
        assert_eq!(parts("npm test"), (vec!["npm test".to_owned()], false));
        assert_eq!(
            parts("npm test && rm -rf / ; ls | wc\nid"),
            (
                ["npm test", "rm -rf /", "ls", "wc", "id"].map(str::to_owned).to_vec(),
                false
            )
        );
    }

    #[test]
    fn quotes_hold_text_together_but_not_expansions() {
        assert_eq!(parts(r#"echo 'a && b'"#), (vec!["echo 'a && b'".to_owned()], false));
        assert_eq!(parts(r#"echo "a ; b""#), (vec![r#"echo "a ; b""#.to_owned()], false));
        let (found, hides_more) = parts(r#"echo "$(rm -rf /)""#);
        assert!(hides_more);
        assert!(found.iter().any(|part| part.contains("rm -rf /")), "{found:?}");
        assert!(parts("echo `id`").1);
        assert!(!parts("echo '$(id)'").1);
    }

    #[test]
    fn a_redirect_is_never_covered_by_the_command_before_it() {
        assert!(parts("npm test > ~/.zshrc").1);
        assert!(parts("npm test >> log.txt").1);
        assert!(parts("npm test >&log.txt").1);
        assert!(!parts(r"echo a \> b").1);
        assert_eq!(
            parts("npm test 2>&1 | tail -3 2>/dev/null"),
            (vec!["npm test".to_owned(), "tail -3".to_owned()], false)
        );
    }
}
