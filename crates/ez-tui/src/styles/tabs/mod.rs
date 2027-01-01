//! Session tabs over the conversation: plain view struct, trait and layout.

pub mod blocks;
pub mod boxes;
pub mod folder;
pub mod numbers;
pub mod underline;

use ez_protocol::TabsStyle;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{clip, fill, put_str, spin_glyph};
use crate::prompt::wrap::cells;
use crate::store::glide::{Glide, Way};
use crate::store::{AppState, SessionView};
use crate::styles::{DrawCtx, StyleEntry, Styles};
use crate::theme::Hue;

/// What a session is doing, as its tab tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    /// Nothing.
    Waits,
    /// A turn runs.
    Works,
    /// It asked something.
    NeedsYou,
    /// A turn ended while another session was on screen.
    Done,
}

/// One tab as a style sees it.
#[derive(Debug, Clone)]
pub struct Tab {
    /// Stable index in the open-session list.
    pub index: usize,
    /// Session identifier, empty while the current session has not reported one.
    pub id: String,
    /// Clipped display text.
    pub text: String,
    /// Width of the text in characters.
    pub len: u16,
    /// Whether this is the open session.
    pub cur: bool,
    /// One-based tab number.
    pub n: usize,
    /// What the session is doing.
    pub doing: Doing,
    /// State mark glyph.
    pub mark: char,
    /// Colour of the state mark.
    pub mark_hue: Hue,
    /// Left cell of the tab.
    pub x: u16,
    /// Top row of the tab.
    pub y: u16,
}

/// Drawing contract for one tabs style.
pub trait TabLook: Sync {
    /// Rows the style occupies above the line under the tabs.
    fn rows(&self) -> u16;
    /// Rows of a tab that can be clicked.
    fn touch(&self) -> u16 {
        self.rows()
    }
    /// Whether a line runs under all the tabs, which the open one joins.
    fn joins_line(&self) -> bool {
        false
    }
    /// Gap in cells between adjacent tabs.
    fn gap(&self) -> u16 {
        1
    }
    /// Cells one tab occupies.
    fn size(&self, tab: &Tab) -> u16;
    /// Where the closing sign sits, counted from the tab's left cell, when the style draws one.
    fn close(&self, _tab: &Tab) -> Option<u16> {
        None
    }
    /// Draws one tab at its position.
    fn draw(&self, ctx: &mut DrawCtx, tab: &Tab);
    /// Draws the light on the open tab, which is on its way there when another one was open, over all tabs.
    fn light(&self, _ctx: &mut DrawCtx, _tab: &Tab, _place: Rect) {}
}

/// Every session tabs style. A new one is a file in this folder and a row here.
pub static STYLES: Styles<TabsStyle, dyn TabLook> = Styles {
    name: "session tabs",
    all: &[
        StyleEntry {
            choice: TabsStyle::Folder,
            name: "Folder",
            note: "The open tab joins the line under it",
            look: &folder::Folder,
        },
        StyleEntry {
            choice: TabsStyle::Blocks,
            name: "Blocks",
            note: "The open tab is lit, the rest are quiet",
            look: &blocks::Blocks,
        },
        StyleEntry {
            choice: TabsStyle::Underline,
            name: "Underline",
            note: "Lightest. A line under the open one",
            look: &underline::Underline,
        },
        StyleEntry {
            choice: TabsStyle::Numbers,
            name: "Numbers",
            note: "Numbered, like tmux",
            look: &numbers::Numbers,
        },
        StyleEntry {
            choice: TabsStyle::Boxes,
            name: "Boxes",
            note: "Most visible, two rows taller",
            look: &boxes::Boxes,
        },
    ],
    get: |choices| choices.tabs,
    set: |choices, choice| choices.tabs = choice,
};

/// The tabs with their titles shortened, the open one last, until they fit in `room` or can get no shorter.
fn clipped(style: &dyn TabLook, mut tabs: Vec<Tab>, room: u16) -> Vec<Tab> {
    let mut max = 36usize;
    while max > 8 && layout_width(style, &tabs, max, style.gap()) > usize::from(room) {
        max -= 1;
    }
    for tab in &mut tabs {
        let limit = if tab.cur { 36 } else { max };
        tab.text = clip(&tab.text, limit);
        tab.len = cells(&tab.text) as u16;
    }
    tabs
}

fn view(state: &AppState) -> Vec<Tab> {
    let current = state.tabs.current();
    state
        .sessions_open()
        .enumerate()
        .map(|(index, open)| {
            let (mark, mark_hue) = mark(state, open);
            Tab {
                index,
                id: open.id.clone(),
                len: cells(&open.title) as u16,
                text: open.title.clone(),
                cur: index == current,
                n: index + 1,
                doing: doing(open),
                mark,
                mark_hue,
                x: 0,
                y: 0,
            }
        })
        .collect()
}

/// The sign that says what a session is doing: working, waiting for you, done while you were away.
pub(crate) fn mark(state: &AppState, open: &SessionView) -> (char, Hue) {
    match doing(open) {
        Doing::NeedsYou => ('●', Hue::Acc),
        Doing::Works => {
            let spin = spin_glyph(state.motion, state.tick_ms).chars().next();
            (spin.unwrap_or('·'), Hue::Acc)
        }
        Doing::Done => ('✓', Hue::Ok),
        Doing::Waits => ('·', Hue::Line),
    }
}

/// What a session is doing now.
pub(crate) fn doing(open: &SessionView) -> Doing {
    if open.needs_you() {
        Doing::NeedsYou
    } else if open.is_busy() {
        Doing::Works
    } else if open.done_unseen {
        Doing::Done
    } else {
        Doing::Waits
    }
}

/// Lays out and draws the open tabs in the available width at (x, y), registering click targets.
pub fn draw(ctx: &mut DrawCtx, state: &mut AppState, x: u16, y: u16, width: u16) {
    let style = STYLES.look(&state.styles);
    let gap = style.gap();
    let mut tabs = clipped(style, view(state), width.saturating_sub(9));
    fill(ctx.buf, Rect::new(x, y, width, style.rows()), ctx.pal.canvas());
    if style.joins_line() {
        let line = "─".repeat(usize::from(width));
        put_str(ctx.buf, x, y + style.rows(), width, &line, ctx.pal.line());
    }
    let end = x.saturating_add(width).saturating_sub(7);
    let current = tabs.iter().position(|tab| tab.cur);
    let reserved = current.map_or(0, |index| style.size(&tabs[index]).saturating_add(gap));
    let (mut cx, mut hidden, mut before_done, mut after_full) = (x, 0usize, false, false);
    for (index, tab) in tabs.iter_mut().enumerate() {
        let size = style.size(tab);
        let before = current.is_some_and(|cur| index < cur);
        let open = if before { !before_done } else { !after_full };
        let reserve = if before { reserved } else { 0 };
        let fits = tab.cur || open && cx.saturating_add(size).saturating_add(reserve) <= end;
        if !fits {
            hidden += 1;
            if before {
                before_done = true
            } else {
                after_full = true
            }
            continue;
        }
        if tab.cur {
            before_done = true;
            after_full = false
        }
        tab.x = cx;
        tab.y = y;
        style.draw(ctx, tab);
        state.add_hit(Rect::new(cx, y, size, style.touch()), format!("tab:{}", tab.index));
        if let Some(at) = style.close(tab) {
            // The sign with a cell on each side, so it is easy to hit.
            state.add_hit(Rect::new(cx + at - 1, y, 3, style.touch()), "tab:close");
        }
        cx = cx.saturating_add(size).saturating_add(gap);
    }
    if let Some(open) = tabs.iter().find(|tab| tab.cur) {
        let mut place = |what, to| state.glides.to(what, Way::cell(to)).round() as u16;
        let left = place(Glide::TabLeft, open.x);
        let length = place(Glide::TabWidth, style.size(open));
        style.light(ctx, open, Rect::new(left, y, length, 1));
    }
    let line = y + style.rows() / 2;
    if hidden > 0 {
        let target = format!("tab:hidden:{hidden}");
        let after = put_str(ctx.buf, cx + 1, line, width, &format!("+{hidden}"), ctx.pal.dim());
        state.add_hit(Rect::new(cx + 1, line, after.saturating_sub(cx + 1), 1), target);
        cx = after + 1;
    }
    let plus_x = cx + 1;
    let plus = if ctx.pal.is_lit() {
        ctx.pal.vio().add_modifier(Modifier::BOLD)
    } else {
        ctx.pal.key()
    };
    let room_for_new = plus_x.saturating_add(5) <= x.saturating_add(width);
    let plus_label = if room_for_new { "+ new" } else { "+" };
    let after_plus = put_str(ctx.buf, plus_x, line, width, plus_label, plus);
    state.add_hit(
        Rect::new(
            plus_x.saturating_sub(1),
            y,
            after_plus.saturating_sub(plus_x) + 2,
            style.touch(),
        ),
        "rail:new",
    );
}

fn layout_width(style: &dyn TabLook, tabs: &[Tab], max: usize, gap: u16) -> usize {
    tabs.iter()
        .map(|tab| {
            let limit = if tab.cur { 36 } else { max };
            let text = clip(&tab.text, limit);
            let len = cells(&text) as u16;
            let sized = Tab {
                text,
                len,
                ..tab.clone()
            };
            usize::from(style.size(&sized)) + usize::from(gap)
        })
        .sum()
}
