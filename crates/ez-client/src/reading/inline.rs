//! Code, bold, italic, struck out text and links inside a line.

/// A stretch of text and the signs around it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Run {
    /// The text without its signs.
    pub text: String,
    /// Between two stars.
    pub strong: bool,
    /// Between single stars or underscores.
    pub slanted: bool,
    /// Between tildes.
    pub struck: bool,
    /// Between backticks.
    pub code: bool,
    /// The words of a link.
    pub link: bool,
    /// The address behind the words of a link.
    pub address: bool,
}

impl Run {
    fn with(&self, text: String) -> Self {
        Self { text, ..self.clone() }
    }
}

/// Splits `text` at its inline signs. A sign without its partner stays as written.
pub fn runs(text: &str) -> Vec<Run> {
    inside(text, &Run::default())
}

fn inside(text: &str, base: &Run) -> Vec<Run> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let before = text[..at].chars().next_back();
        if let Some((found, used)) = span(rest, before, base) {
            if !plain.is_empty() {
                out.push(base.with(std::mem::take(&mut plain)));
            }
            out.extend(found);
            at += used;
            continue;
        }
        let ch = rest.chars().next().unwrap_or(' ');
        plain.push(ch);
        at += ch.len_utf8();
    }
    if !plain.is_empty() {
        out.push(base.with(plain));
    }
    out
}

/// The runs at the start of `text`, and how many bytes they cover.
fn span(text: &str, before: Option<char>, base: &Run) -> Option<(Vec<Run>, usize)> {
    match text.chars().next()? {
        '`' => code(text),
        '[' => link(text, base),
        '*' | '_' | '~' => {
            // Inside a word these are letters: snake_case, 5*3*2.
            if before.is_some_and(char::is_alphanumeric) {
                return None;
            }
            // `__` is left alone: in a reply about code it is `__init__` far more often than bold.
            let sign = ["**", "~~", "*", "_"].into_iter().find(|sign| text.starts_with(sign))?;
            let within = &text[sign.len()..];
            let end = closing(within, sign)?;
            let mut look = base.clone();
            match sign {
                "**" => look.strong = true,
                "~~" => look.struck = true,
                _ => look.slanted = true,
            }
            Some((inside(&within[..end], &look), sign.len() * 2 + end))
        }
        _ => None,
    }
}

fn code(text: &str) -> Option<(Vec<Run>, usize)> {
    let ticks = text.len() - text.trim_start_matches('`').len();
    let sign = &text[..ticks];
    let within = &text[ticks..];
    let end = within.find(sign)?;
    let shown = &within[..end];
    // One space on each side only keeps a tick apart from the signs.
    let shown = shown
        .strip_prefix(' ')
        .and_then(|shown| shown.strip_suffix(' '))
        .filter(|shown| !shown.trim().is_empty())
        .unwrap_or(shown);
    let run = Run {
        text: shown.to_owned(),
        code: true,
        ..Run::default()
    };
    Some((vec![run], ticks * 2 + end))
}

/// The words of a link, then its address when they do not say it themselves.
fn link(text: &str, base: &Run) -> Option<(Vec<Run>, usize)> {
    let middle = text.find("](")?;
    let words = &text[1..middle];
    if words.is_empty() || words.contains('[') || words.contains('\n') {
        return None;
    }
    let address = &text[middle + 2..];
    let end = address.find(')')?;
    let look = Run {
        link: true,
        ..base.clone()
    };
    let mut found = inside(words, &look);
    let address = &address[..end];
    if address != words && !address.is_empty() {
        found.push(Run {
            text: address.to_owned(),
            address: true,
            ..Run::default()
        });
    }
    Some((found, middle + 2 + end + 1))
}

/// Where `sign` closes: after something, outside code, and not in the middle of a word.
fn closing(text: &str, sign: &str) -> Option<usize> {
    if text.starts_with(char::is_whitespace) || text.starts_with(sign) {
        return None;
    }
    let mut in_code = false;
    for (at, ch) in text.char_indices() {
        if ch == '`' {
            in_code = !in_code;
        }
        if in_code || at == 0 || !text[at..].starts_with(sign) {
            continue;
        }
        let before = text[..at].chars().next_back();
        let after = text[at + sign.len()..].chars().next();
        let doubled = sign.len() == 1 && (after == sign.chars().next() || before == sign.chars().next());
        if !doubled && !before.is_some_and(char::is_whitespace) && !after.is_some_and(char::is_alphanumeric) {
            return Some(at);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::runs;

    #[test]
    fn a_link_keeps_its_words_and_its_address_apart() {
        let found = runs("see [the *docs*](https://x.dev)");
        let said: Vec<_> = found
            .iter()
            .map(|run| (run.text.as_str(), run.link, run.address))
            .collect();
        assert_eq!(
            said,
            [
                ("see ", false, false),
                ("the ", true, false),
                ("docs", true, false),
                ("https://x.dev", false, true)
            ]
        );
        assert!(found[2].slanted);
    }
}
