//! Palette mapping and shared drawing helpers for tool styles.

use ratatui::style::{Modifier, Style};

use crate::kit::{FrameRow, Segs, Wash, seg_len, spin_glyph, squares};
use crate::markdown::code_line;
use crate::prompt::wrap::graphemes;
use crate::styles::DrawCtx;
use crate::styles::tools::{Mark, Surface, Tone, ToolLine, ToolView};
use crate::theme::{Hue, Palette};

/// Maps a semantic tone to a palette style.
pub(crate) fn tone_style(tone: Tone, hue: Hue, pal: Palette) -> Style {
    match tone {
        Tone::Text => pal.text(),
        Tone::Ink => pal.ink(),
        Tone::InkBold => pal.ink_bold(),
        Tone::Dim => pal.dim(),
        Tone::Soft => pal.soft(),
        Tone::Line => pal.line(),
        Tone::Acc => pal.acc(),
        Tone::Ok => pal.ok(),
        Tone::Warn => pal.warn(),
        Tone::Err => pal.err(),
        Tone::Vio => pal.vio(),
        Tone::Rose => pal.rose(),
        Tone::Cyan => pal.cyan(),
        Tone::Add => pal.add(),
        Tone::Del => pal.del(),
        Tone::Hue => pal.fg(pal.hue_color(hue)),
        Tone::DimItalic => pal.dim().add_modifier(Modifier::ITALIC),
        Tone::DimUnderline => pal.dim().add_modifier(Modifier::UNDERLINED),
        Tone::AccUnderline => pal.acc().add_modifier(Modifier::UNDERLINED),
        Tone::Key => pal.key(),
    }
}

/// Styles a tool line's runs with the palette.
pub(crate) fn styled(line: &ToolLine, hue: Hue, pal: Palette) -> Segs {
    let plain = |(text, tone): &(String, Tone)| (text.clone(), tone_style(*tone, hue, pal));
    match line.segs.split_last() {
        Some(((code, _), lead)) if line.code && pal.is_lit() => {
            let code = code_line(code, 0, pal).into_iter().skip(1);
            lead.iter().map(plain).chain(code).collect()
        }
        _ => line.segs.iter().map(plain).collect(),
    }
}

/// Resolves a line surface to a palette colour.
pub(crate) fn surface_color(surface: Option<Surface>, pal: Palette) -> Option<Wash> {
    surface.map(|surface| match surface {
        Surface::S1 => pal.s1.into(),
        // A changed line fades to the right, so the code on it stays easy to read.
        Surface::Tint(hue) => Wash::or((hue, 0.26), (hue, 0.1), pal.tint(hue), pal),
        Surface::Faint(hue) => pal.faint(hue).into(),
    })
}

/// Clips styled runs to `width` cells, ending with an ellipsis when cut.
pub(crate) fn fit_line(segs: Segs, width: usize, pal: Palette) -> Segs {
    if seg_len(&segs) <= width {
        return segs;
    }
    if width == 0 {
        return Vec::new();
    }
    let limit = width - 1;
    let mut out: Segs = Vec::new();
    let mut used = 0usize;
    let mut tail = pal.dim();
    'outer: for (text, style) in segs {
        let mut part = String::new();
        for (glyph, glyph_width) in graphemes(&text) {
            if used + glyph_width > limit {
                if !part.is_empty() {
                    out.push((part, style));
                }
                tail = style;
                break 'outer;
            }
            part.push_str(glyph);
            used += glyph_width;
        }
        if !part.is_empty() {
            tail = style;
            out.push((part, style));
        }
    }
    out.push(("…".to_owned(), tail));
    out
}

/// Converts view lines into framed rows that fit `width`.
pub(crate) fn frame_rows(view: &ToolView, width: u16, pal: Palette) -> Vec<FrameRow> {
    let room = usize::from(width.saturating_sub(4));
    view.lines
        .iter()
        .map(|line| FrameRow {
            segs: fit_line(styled(line, view.hue, pal), room, pal),
            bg: surface_color(line.bg, pal),
        })
        .collect()
}

/// State mark character for a style.
pub(crate) fn mark_char(view: &ToolView, ctx: &DrawCtx, tree: bool) -> char {
    match view.mark {
        Mark::Run => spin_glyph(ctx.motion, ctx.tick_ms).chars().next().unwrap_or('·'),
        Mark::Fail if tree => '●',
        Mark::Fail => '✗',
        Mark::Ok if tree => '●',
        Mark::Ok => '✓',
    }
}

/// Added and deleted counts as styled runs.
pub(crate) fn counts(view: &ToolView, pal: Palette) -> Segs {
    let Some(add) = view.add else {
        return Vec::new();
    };
    let mut out = vec![(format!("  +{add}"), pal.add().add_modifier(Modifier::BOLD))];
    if let Some(del) = view.del
        && del > 0
    {
        out.push((format!(" −{del}"), pal.del().add_modifier(Modifier::BOLD)));
    }
    out
}

/// Result summary and duration as styled runs.
/// Added and removed lines as five squares, in a look with light.
pub(crate) fn churn(view: &ToolView, pal: Palette) -> Segs {
    match (view.add, view.del) {
        (Some(add), Some(del)) if pal.is_lit() => {
            let mut out = vec![("  ".to_owned(), pal.text())];
            out.extend(squares(add.into(), del.into(), 5, pal));
            out
        }
        _ => Vec::new(),
    }
}

pub(crate) fn result_segs(view: &ToolView, pal: Palette) -> Segs {
    let mut out = Vec::new();
    if let Some(result) = &view.result {
        let style = if view.hue == Hue::Err { pal.err() } else { pal.text() };
        out.push((format!("{result}  "), style));
    }
    if let Some(d) = &view.d {
        out.push((d.clone(), pal.line()));
    }
    out
}

/// Link label and target as styled runs.
pub(crate) fn link_segs(view: &ToolView, pal: Palette, style: Style) -> Segs {
    match view.link {
        Some((label, _)) => vec![(label.to_owned(), style), ("  ".to_owned(), pal.text())],
        None => Vec::new(),
    }
}

/// Cells left for the argument once everything else on the line has its place.
pub(crate) fn arg_room(view: &ToolView, width: u16, pal: Palette, lead: usize) -> usize {
    let squares = seg_len(&churn(view, pal));
    let link = view.link.map_or(0, |(label, _)| label.chars().count() + 2);
    let taken = lead + seg_len(&counts(view, pal)) + seg_len(&result_segs(view, pal)) + link + squares + 4;
    usize::from(width).saturating_sub(taken).max(8)
}
