//! Code, bold, italic, struck out text and links inside a line.

use ratatui::style::{Modifier, Style};

use crate::kit::Segs;
use crate::theme::Palette;

/// Styles the inline signs of `text`. A sign without its partner stays as written.
pub fn inline(text: &str, base: Style, pal: Palette) -> Segs {
    let mut out: Segs = Vec::new();
    let mut plain = String::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let before = text[..at].chars().next_back();
        if let Some((segs, used)) = span(rest, before, base, pal) {
            if !plain.is_empty() {
                out.push((std::mem::take(&mut plain), base));
            }
            out.extend(segs);
            at += used;
            continue;
        }
        let ch = rest.chars().next().unwrap_or(' ');
        plain.push(ch);
        at += ch.len_utf8();
    }
    if !plain.is_empty() {
        out.push((plain, base));
    }
    out
}

/// A styled run at the start of `text`, and how many bytes it covers.
fn span(text: &str, before: Option<char>, base: Style, pal: Palette) -> Option<(Segs, usize)> {
    let first = text.chars().next()?;
    match first {
        '`' => code(text, pal),
        '[' => link(text, base, pal),
        '*' | '_' | '~' => {
            // Inside a word these are letters: snake_case, 5*3*2.
            if before.is_some_and(char::is_alphanumeric) {
                return None;
            }
            // `__` is left alone: in a reply about code it is `__init__` far more often than bold.
            let (sign, modifier) = [
                ("**", Modifier::BOLD),
                ("~~", Modifier::CROSSED_OUT),
                ("*", Modifier::ITALIC),
                ("_", Modifier::ITALIC),
            ]
            .into_iter()
            .find(|(sign, _)| text.starts_with(sign))?;
            let inside = &text[sign.len()..];
            let end = closing(inside, sign)?;
            let style = if modifier == Modifier::BOLD {
                pal.ink().add_modifier(base.add_modifier | Modifier::BOLD)
            } else {
                base.add_modifier(modifier)
            };
            Some((inline(&inside[..end], style, pal), sign.len() * 2 + end))
        }
        _ => None,
    }
}

fn code(text: &str, pal: Palette) -> Option<(Segs, usize)> {
    let ticks = text.len() - text.trim_start_matches('`').len();
    let sign = &text[..ticks];
    let inside = &text[ticks..];
    let end = inside.find(sign)?;
    let shown = &inside[..end];
    // One space on each side only keeps a tick apart from the signs.
    let shown = shown
        .strip_prefix(' ')
        .and_then(|shown| shown.strip_suffix(' '))
        .filter(|shown| !shown.trim().is_empty())
        .unwrap_or(shown);
    Some((vec![(shown.to_owned(), pal.cyan())], ticks * 2 + end))
}

/// The words of a link, then its address when they do not say it themselves.
fn link(text: &str, base: Style, pal: Palette) -> Option<(Segs, usize)> {
    let middle = text.find("](")?;
    let words = &text[1..middle];
    if words.is_empty() || words.contains('[') || words.contains('\n') {
        return None;
    }
    let address = &text[middle + 2..];
    let end = address.find(')')?;
    let mut segs = inline(words, base.patch(pal.cyan()).add_modifier(Modifier::UNDERLINED), pal);
    let address = &address[..end];
    if address != words && !address.is_empty() {
        segs.push((format!(" ({address})"), pal.dim()));
    }
    Some((segs, middle + 2 + end + 1))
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
    use super::inline;
    use crate::theme::Palette;
    use ez_protocol::Look;
    use ratatui::style::Modifier;

    fn runs(text: &str) -> Vec<(String, char)> {
        let pal = Palette::for_look(Look::Void);
        let kind = |style: ratatui::style::Style| match style {
            style if style.fg == pal.cyan().fg => 'c',
            style if style.add_modifier.contains(Modifier::BOLD) => 'b',
            style if style.add_modifier.contains(Modifier::ITALIC) => 'i',
            style if style.add_modifier.contains(Modifier::CROSSED_OUT) => 's',
            _ => '.',
        };
        let segs = inline(text, pal.text(), pal);
        segs.into_iter().map(|(text, style)| (text, kind(style))).collect()
    }

    fn run(text: &str, kind: char) -> (String, char) {
        (text.to_owned(), kind)
    }

    #[test]
    fn signs_become_style() {
        assert_eq!(
            runs("a **b `c`** *d* ~~e~~"),
            [
                run("a ", '.'),
                run("b ", 'b'),
                run("c", 'c'),
                run(" ", '.'),
                run("d", 'i'),
                run(" ", '.'),
                run("e", 's')
            ]
        );
        assert_eq!(runs("`` a`b ``"), [run("a`b", 'c')]);
        assert_eq!(
            runs("[docs](https://x.dev)"),
            [run("docs", 'c'), run(" (https://x.dev)", '.')]
        );
    }

    #[test]
    fn what_is_not_a_sign_stays() {
        for text in [
            "snake_case_name",
            "5*3*2",
            "a * b * c",
            "**open",
            "`open",
            "[x] done",
            "2 ** 3 ** 4",
            "__init__.py is a file",
            "é*",
        ] {
            assert_eq!(runs(text), [run(text, '.')], "{text}");
        }
    }
}
