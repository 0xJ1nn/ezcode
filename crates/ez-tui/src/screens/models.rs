//! The model picker: a list of models with a search field.

use ez_protocol::ModelId;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{ScrollMetrics, button, clip, field, put_right, put_segs, put_str, scrollbar, select_row, wrap_text};
use crate::screens::dialogs::center_dialog;
use crate::screens::session::draw_behind;
use crate::store::AppState;
use crate::theme::{Hue, Palette};

const EMPTY: &str = "No models listed yet. Write provider/model, or connect a provider with /login.";

const NOTHING_FITS: &str = "Nothing fits. Write provider/model to use a model that is not listed.";

const AS_WRITTEN: &str = "use as written";

/// One row of the model list: its name, the model it stands for, and a note at the right edge.
#[derive(Debug, Clone)]
pub(crate) struct PickerRow {
    /// The name shown on the left.
    pub(crate) name: String,
    /// The model to use, when this row stands for one.
    pub(crate) model: Option<ModelId>,
    /// The note at the right edge, when there is one.
    pub(crate) right: &'static str,
}

/// The models that fit the search, with the typed name last when it is not listed.
pub(crate) fn picker_rows(state: &AppState) -> Vec<PickerRow> {
    let mut rows: Vec<PickerRow> = state
        .models_found()
        .into_iter()
        .map(|entry| PickerRow {
            name: format!("{}/{}", entry.provider, entry.id),
            model: Some(entry.model_id()),
            right: if entry.provider == state.view.model.provider && entry.id == state.view.model.id {
                "in use"
            } else {
                ""
            },
        })
        .collect();
    if let Some(written) = written_model(state)
        && !rows.iter().any(|row| row.model.as_ref() == Some(&written))
    {
        rows.push(PickerRow {
            name: format!("{}/{}", written.provider, written.id),
            model: Some(written),
            right: AS_WRITTEN,
        });
    }
    rows
}

/// The `provider/id` typed into the search when none of the listed models has that name.
fn written_model(state: &AppState) -> Option<ModelId> {
    let text = state.query.trim();
    let (provider, id) = text.split_once('/')?;
    if provider.is_empty() || id.is_empty() || id.ends_with('/') || text.chars().any(char::is_whitespace) {
        return None;
    }
    Some(ModelId {
        provider: provider.to_owned(),
        id: id.to_owned(),
    })
}

/// The search field and how many of the listed models fit what is written, no further than `right`.
pub(crate) fn draw_search(
    buf: &mut Buffer,
    (row, right): (Rect, u16),
    rows: &[PickerRow],
    state: &AppState,
    pal: Palette,
) {
    let listed = |row: &&PickerRow| row.model.is_some() && row.right != AS_WRITTEN;
    let count = rows.iter().filter(listed).count();
    field(buf, row, &state.query, "type to search", pal);
    let x = row.right() + 2;
    let room = usize::from(right.saturating_sub(x));
    let count = clip(&format!("{count} found"), room);
    put_str(buf, x, row.y, room as u16, &count, pal.dim());
}

/// Draws the picker over the session.
pub fn draw_models(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    state.tab = 0;
    draw_behind(buf, area, state, pal);
    let inner = center_dialog(buf, area, (108, 28), ("model", Hue::Cyan), pal);
    let rows = picker_rows(state);
    let row = Rect::new(inner.x + 1, inner.y + 1, 44.min(inner.width.saturating_sub(2)), 1);
    draw_search(buf, (row, inner.right()), &rows, state, pal);
    let top = inner.y + 3;
    let foot = inner.bottom().saturating_sub(2);
    let place = Rect::new(inner.x, top, inner.width, foot.saturating_sub(top + 1));
    draw_rows(buf, place, &rows, state, pal, "models:row");
    let end = button(buf, inner.x + 1, foot, "⏎", "use", true, pal);
    state.add_hit(Rect::new(inner.x + 1, foot, end - (inner.x + 1), 1), "models:use");
    let keys = [
        ("↑↓", pal.ink_bold()),
        (" move  ", pal.dim()),
        ("providers and keys: ", pal.dim()),
        ("/login", pal.ink_bold()),
    ];
    put_segs(buf, end + 2, foot, inner.right().saturating_sub(end + 2), &keys);
}

/// The list of models, one line each.
pub(crate) fn draw_rows(
    buf: &mut Buffer,
    area: Rect,
    rows: &[PickerRow],
    state: &mut AppState,
    pal: Palette,
    hit: &str,
) {
    if rows.is_empty() {
        let why = if state.catalog.entries.is_empty() {
            EMPTY
        } else {
            NOTHING_FITS
        };
        for (i, line) in wrap_text(why, usize::from(area.width.saturating_sub(4)))
            .into_iter()
            .enumerate()
        {
            put_str(
                buf,
                area.x + 3,
                area.y + i as u16,
                area.width.saturating_sub(4),
                &line,
                pal.dim(),
            );
        }
        return;
    }
    state.selected = state.selected.min(rows.len() - 1);
    let view = usize::from(area.height).max(1);
    let first = (state.selected + 1).saturating_sub(view);
    let right = rows.iter().map(|row| row.right.chars().count()).max().unwrap_or(0) as u16;
    let room = usize::from(area.width.saturating_sub(right + 6));
    for (y, (index, row)) in (area.y..).zip(rows.iter().enumerate().skip(first).take(view)) {
        let picked = index == state.selected;
        if picked {
            select_row(buf, area.x + 1, y, area.width.saturating_sub(2), pal);
        }
        let ink = if picked { pal.ink_bold() } else { pal.ink() };
        let shown = clip_middle(&row.name, room);
        put_name(buf, area.x + 3, y, &shown, ink, pal, row.model.is_some());
        put_right(buf, area.right().saturating_sub(2), y, &[(row.right, pal.dim())]);
        state.add_hit(
            Rect::new(area.x + 1, y, area.width.saturating_sub(2), 1),
            format!("{hit}:{index}"),
        );
    }
    let metrics = ScrollMetrics {
        total: rows.len(),
        view,
        off: first,
    };
    scrollbar(buf, area.right() - 1, area.y, view as u16, metrics, pal);
}

/// The provider and slash dim, the model id in ink.
fn put_name(buf: &mut Buffer, x: u16, y: u16, name: &str, ink: Style, pal: Palette, model: bool) {
    let Some((provider, id)) = name.split_once('/') else {
        let style = if model { pal.dim() } else { ink };
        put_str(buf, x, y, name.chars().count() as u16, name, style);
        return;
    };
    let end = put_str(
        buf,
        x,
        y,
        provider.chars().count() as u16 + 1,
        &format!("{provider}/"),
        pal.dim(),
    );
    put_str(buf, end, y, id.chars().count() as u16, id, ink);
}

/// Keeps both ends of a long name, with an ellipsis in the middle.
fn clip_middle(text: &str, n: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= n {
        return text.to_owned();
    }
    if n < 2 {
        return clip(text, n);
    }
    let head = (n - 1) / 2;
    let tail = n - 1 - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}
