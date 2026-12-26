//! The words of one command as the program sees them, with what only the shell knows marked as unknown.

use std::iter::Peekable;
use std::str::Chars;

/// Stands for text the shell works out while it runs: a variable, the output of a command, a choice in braces.
pub(crate) const UNKNOWN: char = '\u{fffc}';

/// The same between double quotes, where it stays one word whatever it holds.
pub(crate) const QUOTED: char = '\u{fffb}';

/// True when only the shell knows a part of the text.
pub(crate) fn is_open(text: &str) -> bool {
    text.contains([UNKNOWN, QUOTED])
}

/// The program a word names, without its folder or the `=` zsh takes in front. An unquoted variable in front of the
/// `/` may hold a whole command, so such a word stays as it is.
pub(crate) fn name(word: &str) -> &str {
    if word.contains(UNKNOWN) {
        return word;
    }
    word.rsplit('/').next().unwrap_or(word).trim_start_matches('=')
}

/// The words of one command with their quotes and backslashes taken off.
pub(crate) fn words(command: &str) -> Vec<String> {
    split(command, |ch| ch)
}

/// The same words with every pattern for file names marked as unknown, since the shell puts in the files it finds.
pub(crate) fn matched_words(command: &str) -> Vec<String> {
    let marked = split(command, |ch| if matches!(ch, '*' | '?' | '[') { QUOTED } else { ch });
    let is_test = |word: &String| matches!(word.as_str(), "[" | "[[");
    let words = words(command).into_iter().zip(marked);
    words
        .map(|(word, marked)| if is_test(&word) { word } else { marked })
        .collect()
}

/// Splits a command into words. What stands outside quotes goes through `bare` first.
fn split(command: &str, bare: fn(char) -> char) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = command.chars().peekable();
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (None, ch) if ch.is_whitespace() => words.extend(word.take()),
            (None, '$') if chars.next_if_eq(&'\'').is_some() => {
                word.get_or_insert_default().push_str(&spelled_out(&mut chars));
            }
            // `$"…"` is a quote like any other.
            (None, '$') if chars.peek() == Some(&'"') => {}
            (None, '$') => word.get_or_insert_default().push(variable(&mut chars)),
            (Some('"'), '$') => {
                let found = variable(&mut chars);
                let found = if found == UNKNOWN { QUOTED } else { found };
                word.get_or_insert_default().push(found);
            }
            (Some('"'), UNKNOWN) => word.get_or_insert_default().push(QUOTED),
            (None, '\'' | '"') => {
                quote = Some(ch);
                word.get_or_insert_default();
            }
            (Some(open), ch) if open == ch => quote = None,
            (None | Some('"'), '\\') => word
                .get_or_insert_default()
                .extend(chars.next().filter(|ch| *ch != '\n')),
            (None, ch) => word.get_or_insert_default().push(bare(ch)),
            (Some(_), ch) => word.get_or_insert_default().push(ch),
        }
    }
    words.extend(word);
    words
}

/// The text of a here-document once the shell has filled it in. `${…}` and `$(…)` were marked before.
pub(crate) fn filled_in(text: &str) -> String {
    let mut filled = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                let escaped = chars.next_if(|ch| matches!(ch, '$' | '`' | '\\'));
                filled.push(escaped.unwrap_or('\\'));
            }
            '$' => filled.push(variable(&mut chars)),
            ch => filled.push(ch),
        }
    }
    filled
}

/// Reads past the variable after a `$`. A `$` that names none is itself, and `${…}` was marked before.
fn variable(chars: &mut Peekable<Chars<'_>>) -> char {
    if chars
        .next_if(|ch| ch.is_ascii_digit() || "@*#?!-$".contains(*ch))
        .is_some()
    {
        return UNKNOWN;
    }
    let mut named = false;
    while chars.next_if(|ch| ch.is_ascii_alphanumeric() || *ch == '_').is_some() {
        named = true;
    }
    if named { UNKNOWN } else { '$' }
}

/// The text of `$'…'`. A backslash in it can spell any character, so what holds one is unknown.
fn spelled_out(chars: &mut Peekable<Chars<'_>>) -> String {
    let mut text = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' => break,
            '\\' => {
                chars.next();
                text.push(UNKNOWN);
            }
            ch => text.push(ch),
        }
    }
    text
}

/// True when the pattern could match the command, whatever its unknown parts turn out to be.
pub(crate) fn could_match(pattern: &str, command: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    // The places in the pattern that what was read so far can have led to.
    let mut places = vec![false; pattern.len() + 1];
    reach(&mut places, &pattern, 0);
    for ch in command.chars() {
        let Some(first) = places.iter().position(|reached| *reached) else {
            return false;
        };
        if matches!(ch, UNKNOWN | QUOTED) {
            places[first..].fill(true);
            continue;
        }
        let mut next = vec![false; pattern.len() + 1];
        for (at, wanted) in pattern.iter().enumerate().skip(first) {
            if places[at] && *wanted == '*' {
                reach(&mut next, &pattern, at);
            } else if places[at] && *wanted == ch {
                reach(&mut next, &pattern, at + 1);
            }
        }
        places = next;
    }
    places[pattern.len()]
}

/// Marks a place, and those after it that need no more text.
fn reach(places: &mut [bool], pattern: &[char], at: usize) {
    places[at] = true;
    let mut at = at;
    while pattern.get(at) == Some(&'*') {
        at += 1;
        places[at] = true;
    }
}

#[cfg(test)]
mod tests {
    use super::{could_match, matched_words, words};

    #[test]
    fn words_lose_their_quotes() {
        assert_eq!(words(r#"r\m -"rf" 'a b'  c"#), ["rm", "-rf", "a b", "c"]);
        assert_eq!(words("a ''"), ["a", ""]);
        assert_eq!(words(r#"$"git" $'push'"#), ["git", "push"]);
    }

    #[test]
    fn what_the_shell_fills_in_is_unknown() {
        assert_eq!(
            words(r#"$a "x$b y" '$c' \$d 5$ $'\x67it'"#),
            ["\u{fffc}", "x\u{fffb} y", "$c", "$d", "5$", "\u{fffc}67it"]
        );
        assert_eq!(words("pu$@sh $1a"), ["pu\u{fffc}sh", "\u{fffc}a"]);
    }

    #[test]
    fn a_pattern_outside_quotes_is_unknown() {
        assert_eq!(
            matched_words(r#"rm *.o a\* 'b*' "c?" [ [ab]"#),
            ["rm", "\u{fffb}.o", "a*", "b*", "c?", "[", "\u{fffb}ab]"]
        );
    }

    #[test]
    fn an_unknown_part_can_be_anything() {
        for command in [
            "git \u{fffc}",
            "git\u{fffc}push",
            "\u{fffc} push",
            "\u{fffc}",
            "git pu\u{fffc}sh -f",
        ] {
            assert!(could_match("git push*", command), "{command}");
        }
        for command in [
            "git log \u{fffc}",
            "echo \u{fffc}",
            "gitk \u{fffc}",
            "git pull \u{fffc}",
        ] {
            assert!(!could_match("git push*", command), "{command}");
        }
        assert!(could_match("rm *.o", "rm a\u{fffc}"));
        assert!(!could_match("rm *.o", "rm \u{fffc}.c"));
    }
}
