//! Shared viewport helpers for pages that scroll in a short or narrow window.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::put_str;
use crate::store::AppState;
use crate::theme::Palette;

/// The visible part of a scrollable page.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PageViewport {
    /// First visible content row.
    pub off: usize,
    /// Content rows visible at once.
    pub view: usize,
    /// Whether a footer hint row is reserved.
    pub scrollable: bool,
}

/// Clamps the page scroll offset and reserves a footer row when content overflows.
pub(crate) fn begin(state: &mut AppState, page: Rect, total: usize) -> PageViewport {
    let scrollable = total > usize::from(page.height);
    let view = if scrollable {
        usize::from(page.height.saturating_sub(1))
    } else {
        usize::from(page.height)
    };
    let off = if scrollable {
        state.page_scroll.min(total.saturating_sub(view))
    } else {
        0
    };
    state.page_scroll = off;
    PageViewport { off, view, scrollable }
}

/// Copies the visible rows of a virtual page into the screen buffer.
pub(crate) fn copy_rows(buf: &mut Buffer, page: Rect, source: &Buffer, vp: PageViewport) {
    if vp.view == 0 {
        return;
    }
    for row in 0..vp.view {
        let src_y = vp.off + row;
        let dst_y = page.y + row as u16;
        if dst_y >= page.bottom() || src_y >= usize::from(source.area.height) {
            break;
        }
        for x in 0..page.width {
            let src_x = x;
            if src_x >= source.area.width {
                break;
            }
            if let Some(cell) = source.cell((src_x, src_y as u16)).cloned()
                && let Some(dst) = buf.cell_mut((page.x + x, dst_y))
            {
                *dst = cell;
            }
        }
    }
}

/// A short hint of how much content is above and below the viewport.
pub(crate) fn more_label(off: usize, view: usize, total: usize) -> Option<String> {
    let right = total.saturating_sub(off + view);
    match (off, right) {
        (0, 0) => None,
        (0, right) => Some(format!("↓ {right} more")),
        (left, 0) => Some(format!("↑ {left} above")),
        (left, right) => Some(format!("↑ {left} above   ↓ {right} more")),
    }
}

/// Draws the scroll hint on the footer row reserved by [`begin`].
pub(crate) fn draw_footer(buf: &mut Buffer, page: Rect, vp: PageViewport, total: usize, pal: Palette) {
    if !vp.scrollable {
        return;
    }
    if let Some(more) = more_label(vp.off, vp.view, total) {
        let y = page.bottom().saturating_sub(1);
        put_str(buf, page.x + 1, y, page.width.saturating_sub(2), &more, pal.dim());
    }
}
