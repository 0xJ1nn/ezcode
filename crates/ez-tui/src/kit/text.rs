//! Shared text measurement, wrapping, clipping and animation helpers.

use ez_motion::loaders::braille;
use ez_protocol::Motion;
use ratatui::style::{Modifier, Style};

use crate::kit::lines::Segs;
use crate::prompt::wrap::{cells, graphemes};
use crate::theme::Palette;

/// Total display width of styled runs.
pub fn seg_len(segs: &[(String, Style)]) -> usize {
    segs.iter().map(|(text, _)| cells(text)).sum()
}

/// Left and right runs on one line, with a gap of at least one cell between them.
pub fn lr(mut left: Segs, right: Segs, width: usize, pal: Palette) -> Segs {
    let gap = width.saturating_sub(seg_len(&left) + seg_len(&right)).max(1);
    left.push((" ".repeat(gap), pal.text()));
    left.extend(right);
    left
}

/// Clips text to `n` terminal cells, adding an ellipsis when it does not fit.
pub fn clip(text: &str, n: usize) -> String {
    if cells(text) <= n {
        return text.to_owned();
    }
    if n < 2 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for (glyph, width) in graphemes(text) {
        if used + width > n - 1 {
            break;
        }
        out.push_str(glyph);
        used += width;
    }
    out.push('…');
    out
}

/// Pads or truncates text to exactly `n` terminal cells.
pub fn pad(text: &str, n: usize) -> String {
    let width = cells(text);
    if width >= n {
        let mut out = String::new();
        let mut used = 0;
        for (glyph, glyph_width) in graphemes(text) {
            if used + glyph_width > n {
                break;
            }
            out.push_str(glyph);
            used += glyph_width;
        }
        out.push_str(&" ".repeat(n.saturating_sub(used)));
        return out;
    }
    let mut out = text.to_owned();
    out.push_str(&" ".repeat(n - width));
    out
}

/// Formats a token count with a `k` suffix from 1000 up.
pub fn fmt_short(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..999_950 => format!("{:.1}k", n as f64 / 1_000.0).replace(".0k", "k"),
        _ => format!("{:.1}M", n as f64 / 1_000_000.0).replace(".0M", "M"),
    }
}

/// Returns the active braille spinner glyph or a quiet dot when motion is off.
pub fn spin_glyph(motion: Motion, tick_ms: u64) -> String {
    if motion == Motion::Off {
        "·".to_owned()
    } else {
        braille::glyph(tick_ms).to_string()
    }
}

/// A shimmering label: a bright band sweeps the word once every 1.2 seconds.
pub fn shim(word: &str, tick_ms: u64, motion: Motion, base: Style, pal: Palette) -> Segs {
    if motion != Motion::Full {
        return vec![(word.to_owned(), base)];
    }
    let n = word.chars().count() as f64;
    let pos = (tick_ms as f64 / 1200.0).fract() * (n + 8.0) - 4.0;
    word.chars()
        .enumerate()
        .map(|(i, ch)| {
            let dist = (i as f64 - pos).abs();
            let style = if dist < 1.2 {
                pal.ink_bold()
            } else if dist < 2.4 {
                base.add_modifier(Modifier::BOLD)
            } else {
                base
            };
            (ch.to_string(), style)
        })
        .collect()
}

/// Wraps styled runs to `width`, indenting each line by `indent` spaces.
pub fn wrap_segs(segs: &[(String, Style)], width: usize, indent: usize, pal: Palette) -> Vec<Segs> {
    let limit = width.saturating_sub(indent).max(1);
    let mut words: Vec<(String, Style)> = Vec::new();
    for (text, style) in segs {
        for token in split_runs(text) {
            // A word longer than a line goes on in the next one; cut off, it would be lost.
            let mut part = String::new();
            let mut part_width = 0usize;
            for (glyph, glyph_width) in graphemes(&token) {
                if !part.is_empty() && part_width + glyph_width > limit {
                    words.push((std::mem::take(&mut part), *style));
                    part_width = 0;
                }
                part.push_str(glyph);
                part_width += glyph_width;
            }
            if !part.is_empty() {
                words.push((part, *style));
            }
        }
    }
    let mut lines: Vec<Segs> = Vec::new();
    let mut cur: Segs = Vec::new();
    let mut used = 0usize;
    for (word, style) in words {
        let len = cells(&word);
        if word.chars().all(char::is_whitespace) {
            if used > 0 {
                cur.push((" ".to_owned(), pal.text()));
                used += 1;
            }
            continue;
        }
        if used + len > limit && used > 0 {
            while cur.last().is_some_and(|(t, _)| t == " ") {
                cur.pop();
            }
            lines.push(cur);
            cur = Vec::new();
            used = 0;
        }
        cur.push((word, style));
        used += len;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if indent > 0 {
        for line in &mut lines {
            line.insert(0, (" ".repeat(indent), pal.text()));
        }
    }
    lines
}

fn split_runs(text: &str) -> Vec<String> {
    let mut runs = Vec::new();
    let mut cur = String::new();
    let mut space: Option<bool> = None;
    for ch in text.chars() {
        let is_space = ch.is_whitespace();
        if let Some(prev) = space
            && prev != is_space
            && !cur.is_empty()
        {
            runs.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
        space = Some(is_space);
    }
    if !cur.is_empty() {
        runs.push(cur);
    }
    runs
}

/// How long something took, short enough for one column.
pub fn fmt_duration(ms: u64) -> String {
    if ms < 10_000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else {
        match (ms as f64 / 1000.0).round() as u64 {
            seconds @ 0..60 => format!("{seconds}s"),
            seconds => format!("{}m {}s", seconds / 60, seconds % 60),
        }
    }
}

/// A path with the user's home folder written as `~`.
pub fn tilde(path: &str) -> String {
    let home = ez_protocol::home::home()
        .map(|home| home.display().to_string())
        .unwrap_or_default();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\')) => {
            format!("~{rest}")
        }
        _ => path.to_owned(),
    }
}

/// A share in percent. Something is never "0%".
pub fn fmt_percent(share: f64) -> String {
    match (share * 100.0).round() as u64 {
        0 => "<1%".to_owned(),
        whole => format!("{whole}%"),
    }
}

#[cfg(test)]
mod tests {
    use super::fmt_duration;

    #[test]
    fn a_long_time_is_told_in_minutes() {
        let told = [4_230, 41_400, 59_700, 304_000].map(fmt_duration);
        assert_eq!(told, ["4.2s", "41s", "1m 0s", "5m 4s"]);
    }
}
