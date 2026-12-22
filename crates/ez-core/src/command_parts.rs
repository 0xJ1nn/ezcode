//! Splits a shell command into the commands it would run, so a rule for one never covers another.

use std::iter::Peekable;
use std::str::Chars;

/// The separate commands inside a shell command line, and whether it hides more behind an expansion.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CommandParts {
    /// Each command, trimmed, in the order written. Those inside `$(…)`, backticks and brackets count.
    pub parts: Vec<String>,
    /// True when running it does something no part shows: an expansion runs a command, or output goes to a file.
    pub hides_more: bool,
}

/// Reads quotes the way a shell does: nothing separates inside `'…'`, and `"…"` still expands.
pub(crate) fn command_parts(command: &str) -> CommandParts {
    let mut parts = vec![String::new()];
    let mut hides_more = false;
    let (mut single, mut double) = (false, false);
    let mut chars = command.chars().peekable();
    while let Some(ch) = chars.next() {
        let split = match ch {
            '\\' if !single => {
                push(&mut parts, ch);
                if let Some(next) = chars.next() {
                    push(&mut parts, next);
                }
                continue;
            }
            '\'' if !double => {
                single = !single;
                false
            }
            '"' if !single => {
                double = !double;
                false
            }
            _ if single => false,
            '`' => {
                hides_more = true;
                true
            }
            '$' if chars.peek() == Some(&'(') => {
                hides_more = true;
                true
            }
            _ if double => false,
            '>' if writes_a_file(&mut chars) => {
                hides_more = true;
                false
            }
            '>' => {
                drop_output_number(&mut parts);
                continue;
            }
            ';' | '&' | '|' | '\n' | '(' | ')' | '{' | '}' => true,
            _ => false,
        };
        if split {
            parts.push(String::new());
        } else {
            push(&mut parts, ch);
        }
    }
    let parts = parts
        .into_iter()
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect();
    CommandParts { parts, hides_more }
}

/// Reads past a redirect. Joining the two outputs, or throwing one away, writes nothing.
fn writes_a_file(chars: &mut Peekable<Chars<'_>>) -> bool {
    while chars.next_if(|ch| matches!(ch, '>' | '|')).is_some() {}
    if chars.next_if_eq(&'&').is_some() && chars.next_if(|ch| ch.is_ascii_digit() || *ch == '-').is_some() {
        return false;
    }
    while chars.next_if_eq(&' ').is_some() {}
    let mut target = String::new();
    while let Some(ch) = chars.next_if(|ch| !ch.is_whitespace() && !";&|()".contains(*ch)) {
        target.push(ch);
    }
    target != "/dev/null"
}

/// Takes the `2` of a harmless `2>&1` off the command, which then reads as it does without it.
fn drop_output_number(parts: &mut [String]) {
    if let Some(last) = parts.last_mut() {
        let command = last.trim_end_matches(|ch: char| ch.is_ascii_digit());
        if command.ends_with(' ') {
            last.truncate(command.len());
        }
    }
}

fn push(parts: &mut [String], ch: char) {
    if let Some(last) = parts.last_mut() {
        last.push(ch);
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
