//! Draws code, bold, italic, struck out text and links inside a line.

use ez_client::reading::{Run, runs};
use ratatui::style::{Modifier, Style};

use crate::kit::Segs;
use crate::theme::Palette;

/// Styles the inline signs of `text`. A sign without its partner stays as written.
pub fn inline(text: &str, base: Style, pal: Palette) -> Segs {
    runs(text).into_iter().map(|run| styled(run, base, pal)).collect()
}

fn styled(run: Run, base: Style, pal: Palette) -> (String, Style) {
    if run.code {
        return (run.text, pal.cyan());
    }
    if run.address {
        return (format!(" ({})", run.text), pal.dim());
    }
    let mut style = base;
    if run.link {
        style = style.patch(pal.cyan()).add_modifier(Modifier::UNDERLINED);
    }
    if run.slanted {
        style = style.add_modifier(Modifier::ITALIC);
    }
    if run.struck {
        style = style.add_modifier(Modifier::CROSSED_OUT);
    }
    if run.strong {
        style = pal.ink().add_modifier(style.add_modifier | Modifier::BOLD);
    }
    (run.text, style)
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
