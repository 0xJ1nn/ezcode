//! Splits a shell command into the commands it would run, so a rule for one never covers another.

use std::iter::Peekable;
use std::str::Chars;

use crate::command_here::Awaited;
use crate::command_words::UNKNOWN;

/// What ends a word in a shell. A carriage return does not.
pub(crate) const BREAKS: &str = " \t\n;&|()";

/// How deep substitutions may nest before the rest is given up on.
const NESTING: usize = 32;

/// The separate commands inside a shell command line, and whether it hides more behind an expansion.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CommandParts {
    /// Each command, trimmed, in the order written. [`UNKNOWN`] stands where an expansion was.
    pub parts: Vec<String>,
    /// The commands inside `$(…)`, `<(…)` and backticks.
    pub inner: Vec<String>,
    /// The texts of here-documents, which are a script when a shell reads them.
    pub fed: Vec<String>,
    /// True when running it does something no part shows: an expansion, a here-document, a write to a file,
    /// or quotes that do not close.
    pub hides_more: bool,
    /// True when a command may read what another one writes.
    pub pipes: bool,
    /// True when something does not close, or nests too deeply, so commands may have been missed.
    pub lost: bool,
}

/// Reads a command line the way a shell does: quotes, comments, expansions and here-documents.
pub(crate) fn command_parts(command: &str) -> CommandParts {
    nested_parts(command, NESTING)
}

pub(crate) fn nested_parts(command: &str, depth: usize) -> CommandParts {
    let mut reader = Reader::new(command, depth);
    reader.read(End::Text);
    let mut found = reader.found;
    found.parts = trimmed(reader.parts);
    found
}

pub(crate) fn trimmed(parts: Vec<String>) -> Vec<String> {
    let parts = parts.iter().map(|part| part.trim().to_owned());
    parts.filter(|part| !part.is_empty()).collect()
}

/// What ends the text a reader is in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Text,
    Bracket,
}

pub(crate) struct Reader<'a> {
    pub(crate) chars: Peekable<Chars<'a>>,
    pub(crate) parts: Vec<String>,
    pub(crate) found: CommandParts,
    /// The words that end the here-documents this line opened.
    pub(crate) awaited: Vec<Awaited>,
    /// True where a `#` would begin a comment.
    pub(crate) word_starts: bool,
    /// How many more substitutions may open inside this one.
    pub(crate) depth: usize,
    /// True after a `((`, where `<<` may be a number shifted and not a here-document.
    pub(crate) counts: bool,
    /// How many `case` are open here. Until its `esac`, a `)` ends a pattern.
    pub(crate) cases: usize,
    /// How many brackets are open inside them.
    pub(crate) case_brackets: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(text: &'a str, depth: usize) -> Self {
        Self {
            chars: text.chars().peekable(),
            parts: vec![String::new()],
            found: CommandParts::default(),
            awaited: Vec::new(),
            word_starts: true,
            depth,
            counts: false,
            cases: 0,
            case_brackets: 0,
        }
    }

    pub(crate) fn read(&mut self, end: End) {
        let mut open = 0usize;
        while let Some(ch) = self.chars.next() {
            match ch {
                // A line that goes on below is one line.
                '\\' if self.chars.next_if_eq(&'\n').is_some() => continue,
                '\\' => self.escaped(),
                '\'' => self.single_quoted(),
                '"' => self.double_quoted(),
                '`' => self.backticks(),
                '$' => self.dollar(),
                '#' if self.word_starts => while self.chars.next_if(|ch| *ch != '\n').is_some() {},
                '<' if self.chars.peek() == Some(&'<') => self.here_document(),
                '<' if self.chars.peek() == Some(&'(') => {
                    self.found.pipes = true;
                    self.push(ch);
                    self.substitution();
                }
                '>' if self.writes_a_file() => {
                    self.found.hides_more = true;
                    self.found.pipes |= self.chars.peek() == Some(&'(');
                    self.push(ch);
                }
                '>' => self.drop_output_number(),
                '\n' => {
                    self.split();
                    self.here_bodies();
                }
                '(' if self.is_list() => self.list(),
                '(' | ')' if self.is_in_case() => self.case_bracket(ch),
                '(' => {
                    self.counts |= self.chars.peek() == Some(&'(');
                    open += 1;
                    self.split();
                }
                ')' if open == 0 && end == End::Bracket => return,
                ')' => {
                    open = open.saturating_sub(1);
                    self.split();
                }
                '{' => self.open_brace(),
                '}' if !self.word_starts => {
                    self.found.hides_more = true;
                    self.push(ch);
                }
                '|' => {
                    self.found.pipes = true;
                    self.split();
                }
                ';' | '&' | '}' => self.split(),
                _ => self.push(ch),
            }
            self.word_starts = BREAKS.contains(ch);
        }
        self.found.lost |= end == End::Bracket;
    }

    pub(crate) fn push(&mut self, ch: char) {
        if let Some(last) = self.parts.last_mut() {
            last.push(ch);
        }
    }

    pub(crate) fn split(&mut self) {
        self.count_cases();
        self.parts.push(String::new());
    }

    /// Whether a bracket here belongs to a `case`, whose patterns end in a `)` that nothing opened.
    fn is_in_case(&mut self) -> bool {
        self.split();
        self.cases > 0
    }

    fn case_bracket(&mut self, bracket: char) {
        if bracket == '(' {
            self.case_brackets += 1;
        } else if self.case_brackets > 0 {
            self.case_brackets -= 1;
        } else if let [.., pattern, _] = self.parts.as_mut_slice() {
            // It is compared and not run, so what it leaves open does not matter.
            pattern.retain(|ch| !matches!(ch, '*' | '?' | '[' | '$' | UNKNOWN));
        }
    }

    fn count_cases(&mut self) {
        let mut words = self.parts.last().into_iter().flat_map(|part| part.split_whitespace());
        let leads = ["!", "do", "elif", "else", "if", "then", "time", "until", "while"];
        match words.find(|word| !leads.contains(word)) {
            Some("case") => self.cases += 1,
            Some("esac") => self.cases = self.cases.saturating_sub(1),
            _ => {}
        }
    }

    pub(crate) fn escaped(&mut self) {
        // A line that goes on below is one line.
        if self.chars.next_if_eq(&'\n').is_some() {
            return;
        }
        self.push('\\');
        if let Some(next) = self.chars.next() {
            self.push(next);
        }
    }

    pub(crate) fn single_quoted(&mut self) {
        self.push('\'');
        for ch in self.chars.by_ref() {
            if let Some(last) = self.parts.last_mut() {
                last.push(ch);
            }
            if ch == '\'' {
                return;
            }
        }
        self.unclosed();
    }

    pub(crate) fn unclosed(&mut self) {
        self.found.hides_more = true;
        self.found.lost = true;
    }

    /// Nothing separates in here, but an expansion still runs.
    pub(crate) fn double_quoted(&mut self) {
        self.push('"');
        while let Some(ch) = self.chars.next() {
            match ch {
                '\\' => self.escaped(),
                '`' => self.backticks(),
                '$' => self.dollar_in_quotes(),
                _ => self.push(ch),
            }
            if ch == '"' {
                return;
            }
        }
        self.unclosed();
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
}

#[cfg(test)]
mod tests {
    use super::command_parts;

    fn parts(command: &str) -> (Vec<String>, bool) {
        let found = command_parts(command);
        (found.parts.into_iter().chain(found.inner).collect(), found.hides_more)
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
