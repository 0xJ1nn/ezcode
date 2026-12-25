//! Wrapping the prompt text and placing its caret, measured in terminal cells.

/// Wrapped lines, caret placement and the character range of each line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrapped {
    /// Visible lines of text, including any trailing spaces kept at a soft wrap.
    pub lines: Vec<String>,
    /// Caret row inside `lines`.
    pub row: usize,
    /// Caret column in cells inside `lines[row]`.
    pub col: usize,
    /// Character offset where each line starts in the wrapped input.
    pub starts: Vec<usize>,
}

/// Returns how many terminal cells `ch` occupies by itself.
pub fn char_width(ch: char) -> usize {
    if ch == '\0' || ch.is_control() || is_zero_width(ch) {
        return 0;
    }
    if is_wide(ch) { 2 } else { 1 }
}

/// Total terminal cell width of `text`.
pub fn cells(text: &str) -> usize {
    graphemes(text).into_iter().map(|(_, width)| width).sum()
}

/// One visible cluster of text and the cells it takes. Combining marks, variation selectors,
/// skin tones and joined emoji stay with the character they decorate.
pub fn graphemes(text: &str) -> Vec<(&str, usize)> {
    let mut spans: Vec<(usize, usize, usize)> = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        if ch.is_control() {
            let end = start + ch.len_utf8();
            spans.push((start, end, 0));
            continue;
        }
        let end = start + ch.len_utf8();
        if is_zero_width(ch) {
            match spans.last_mut() {
                Some(last) => last.1 = end,
                None => spans.push((start, end, 1)),
            }
            continue;
        }
        let mut end = end;
        let mut width = char_width(ch);
        if is_regional(ch)
            && let Some(&(at, next)) = chars.peek()
            && is_regional(next)
        {
            chars.next();
            end = at + next.len_utf8();
            width = 2;
        }
        while let Some(&(at, next)) = chars.peek() {
            if next == '\u{200D}' {
                chars.next();
                end = at + next.len_utf8();
                if let Some((after_at, after)) = chars.next_if(|(_, after)| !after.is_control()) {
                    end = after_at + after.len_utf8();
                    width = width.max(char_width(after)).max(2);
                }
                continue;
            }
            if is_zero_width(next) {
                chars.next();
                end = at + next.len_utf8();
                if next == '\u{FE0F}' || next == '\u{20E3}' {
                    width = width.max(2);
                }
                continue;
            }
            break;
        }
        spans.push((start, end, width));
    }
    spans
        .into_iter()
        .map(|(start, end, width)| (&text[start..end], width))
        .collect()
}

/// Width in cells for each character: a cluster's width sits on its first character and its joiners take none.
pub fn widths(text: &str) -> Vec<usize> {
    let mut out = vec![0; text.chars().count()];
    let mut at = 0usize;
    for (glyph, width) in graphemes(text) {
        if let Some(slot) = out.get_mut(at) {
            *slot = width;
        }
        at += glyph.chars().count();
    }
    out
}

fn is_regional(ch: char) -> bool {
    matches!(u32::from(ch), 0x1F1E6..=0x1F1FF)
}

fn is_zero_width(ch: char) -> bool {
    let code = u32::from(ch);
    is_combining(ch)
        || matches!(
            code,
            0x200D | 0x20E3 | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F | 0xE0100..=0xE01EF
        )
}

/// Wraps `text` to `width` cells and finds the caret at `cursor` chars.
pub fn wrap(text: &str, cursor: usize, width: usize) -> Wrapped {
    let chars: Vec<char> = text.chars().collect();
    let widths = widths(text);
    let at = cursor.min(chars.len());
    let limit = width.max(1);
    let mut lines = Vec::new();
    let mut starts = Vec::new();
    let mut row = 0usize;
    let mut col = 0usize;
    let mut start = 0usize;
    while start <= chars.len() {
        let mut end = start;
        let mut space: Option<usize> = None;
        let mut used = 0usize;
        while end < chars.len() && chars[end] != '\n' && (used < limit || widths[end] == 0) {
            let cw = widths[end];
            if end > start && used + cw > limit {
                break;
            }
            if chars[end] == ' ' {
                space = Some(end);
            }
            used += cw;
            end += 1;
        }
        let soft = end < chars.len() && chars[end] != '\n';
        if soft {
            if chars[end] == ' ' {
                end += 1;
            } else if let Some(sp) = space
                && sp > start
            {
                end = sp + 1;
            }
        }
        if at >= start && (at < end || (at == end && !soft)) {
            row = lines.len();
            col = cells(&chars[start..at].iter().collect::<String>());
        } else if at == end && soft {
            row = lines.len() + 1;
            col = 0;
        }
        starts.push(start);
        lines.push(chars[start..end.min(chars.len())].iter().collect());
        start = if soft { end } else { end + 1 };
        if end >= chars.len() && !soft {
            break;
        }
    }
    let row = row.min(lines.len().saturating_sub(1));
    Wrapped {
        lines,
        row,
        col,
        starts,
    }
}

/// Moves the caret one wrapped row up or down, keeping its column where possible.
pub fn move_vertical(text: &str, cursor: usize, width: usize, down: bool) -> Option<usize> {
    let wrapped = wrap(text, cursor, width);
    let target = if down {
        wrapped.row.checked_add(1)?
    } else {
        wrapped.row.checked_sub(1)?
    };
    if target >= wrapped.lines.len() {
        return None;
    }
    let start = wrapped.starts[target];
    let mut used = 0usize;
    let mut offset = 0usize;
    let line = &wrapped.lines[target];
    for width in widths(line) {
        if used + width > wrapped.col {
            break;
        }
        used += width;
        offset += 1;
    }
    Some(start + offset)
}

fn is_combining(ch: char) -> bool {
    matches!(u32::from(ch),
        0x0300..=0x036F
        | 0x0483..=0x0489
        | 0x0591..=0x05BD
        | 0x05BF
        | 0x05C1..=0x05C2
        | 0x05C4..=0x05C5
        | 0x05C7
        | 0x0610..=0x061A
        | 0x064B..=0x065F
        | 0x0670
        | 0x06D6..=0x06DC
        | 0x06DF..=0x06E4
        | 0x06E7..=0x06E8
        | 0x06EA..=0x06ED
        | 0x0E31
        | 0x0E34..=0x0E3A
        | 0x0E47..=0x0E4E
        | 0x1AB0..=0x1AFF
        | 0x1DC0..=0x1DFF
        | 0x20D0..=0x20FF
        | 0xFE20..=0xFE2F)
}

fn is_wide(ch: char) -> bool {
    matches!(u32::from(ch),
        0x1100..=0x115F
        | 0x2329..=0x232A
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE10..=0xFE19
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_is_one_blank_line() {
        let w = wrap("", 0, 10);
        assert_eq!(w.lines, vec![String::new()]);
        assert_eq!((w.row, w.col), (0, 0));
    }

    #[test]
    fn a_line_end_after_a_joiner_is_kept() {
        let text = "a\u{200D}\nbc";
        let whole: String = graphemes(text).iter().map(|(part, _)| *part).collect();
        assert_eq!(whole, text);
        assert_eq!(widths(text), [1, 0, 0, 1, 1]);
    }

    #[test]
    fn one_line_keeps_its_characters_and_caret() {
        let w = wrap("hello", 2, 10);
        assert_eq!(w.lines, vec!["hello".to_owned()]);
        assert_eq!((w.row, w.col), (0, 2));
    }

    #[test]
    fn wraps_at_a_space() {
        let w = wrap("hello world", 0, 5);
        assert_eq!(w.lines, vec!["hello ".to_owned(), "world".to_owned()]);
        assert_eq!(w.lines.len(), 2);
    }

    #[test]
    fn breaks_a_word_longer_than_the_line() {
        let w = wrap("abcdefgh", 0, 3);
        assert_eq!(w.lines, vec!["abc".to_owned(), "def".to_owned(), "gh".to_owned()]);
    }

    #[test]
    fn keeps_trailing_spaces_and_blank_lines() {
        let w = wrap("a  \n\nb  ", 0, 10);
        assert_eq!(w.lines, vec!["a  ".to_owned(), String::new(), "b  ".to_owned()]);
    }

    #[test]
    fn caret_stays_inside_a_wrapped_text_at_every_position() {
        let text = "alpha beta gamma delta\nsecond line\n\nnaïve 日本語 tests";
        for cursor in 0..=text.chars().count() {
            let w = wrap(text, cursor, 7);
            assert!(w.row < w.lines.len(), "row {cursor}");
            assert!(w.col <= 7, "col {cursor}: {}", w.col);
        }
    }

    #[test]
    fn a_space_that_fills_the_line_moves_the_caret_down() {
        let w = wrap("hello ", 6, 5);
        assert_eq!(w.lines, vec!["hello ".to_owned(), String::new()]);
        assert_eq!((w.row, w.col), (1, 0));
    }

    #[test]
    fn accented_and_japanese_text_count_cells() {
        assert_eq!(char_width('é'), 1);
        assert_eq!(char_width('日'), 2);
        let w = wrap("a日本b", 0, 4);
        assert_eq!(w.lines, vec!["a日".to_owned(), "本b".to_owned()]);
        assert_eq!(cells("日本"), 4);
    }

    #[test]
    fn width_one_still_advances() {
        let w = wrap("abc", 0, 1);
        assert_eq!(w.lines, vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]);
        let j = wrap("日本", 0, 1);
        assert_eq!(j.lines.len(), 2);
    }

    #[test]
    fn vertical_moves_stay_on_wrapped_rows() {
        let text = "alpha beta gamma";
        let top = wrap(text, 0, 6);
        assert_eq!(top.lines[0], "alpha ");
        let down = move_vertical(text, 0, 6, true);
        assert_eq!(down, Some(6));
        let up = move_vertical(text, 6, 6, false);
        assert_eq!(up, Some(0));
        assert_eq!(move_vertical(text, 0, 6, false), None);
    }
}
