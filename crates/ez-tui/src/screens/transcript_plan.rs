//! A plan and what becomes of it, matching `brand/tui/src/transcript.js`.

use ez_protocol::{Motion, PermissionMode, Plan, PlanState};
use ratatui::style::Modifier;

use crate::kit::{
    Block, FrameBlock, FrameRow, Segs, Wash, cap_style, lr, plain, primary, seg_len, spin_glyph, wrap_segs,
};
use crate::modes;
use crate::screens::transcript_items::RenderCtx;
use crate::store::{TodoItem, TodoStatus, TranscriptItem};
use crate::theme::{Hue, Palette};

/// The inner width from which the file of a step stands at its right.
const WIDE: usize = 84;
/// The most cells the names of files take.
const FILE: usize = 26;
/// The inner width from which the last hint fits behind the buttons.
const ONE_ROW: usize = 92;
const HINT: &str = "or write what to change";
const CHECKED: &str = "checked by  ";

/// The buttons under a plan: key and word. The first is the filled one.
const BUTTONS: [(&str, &str); 4] = [
    ("y", "build it"),
    ("a", "build on Auto"),
    ("e", "edit"),
    ("esc", "put away"),
];

/// A place to click: row and cell inside the item, how wide it is, and what it does.
pub(super) type Spot = (usize, usize, usize, String);

/// Draws a plan: whole while it waits and once it is accepted, one line when it was put away.
pub(super) fn render_plan(
    blocks: &mut Vec<Block>,
    at: &str,
    plan: &Plan,
    state: &PlanState,
    ctx: &RenderCtx,
    pal: Palette,
) {
    let at = if ctx.timestamps { at } else { "" };
    let accepted = match state {
        PlanState::PutAway => {
            blocks.push(plain(put_away(at, ctx.w, pal)));
            return;
        }
        PlanState::Accepted { .. } => true,
        PlanState::Open => false,
    };
    let inner = ctx.w.saturating_sub(4).max(1);
    let mut lines = body(plan, inner, pal).0;
    if !accepted {
        lines.push(Vec::new());
        lines.push(buttons(inner, pal));
        if inner < ONE_ROW {
            lines.push(vec![(HINT.to_owned(), pal.dim())]);
        }
    }
    let count = plan.steps.len();
    let word = if count == 1 { "step" } else { "steps" };
    let (mark, style) = if accepted {
        ("✓ ", pal.ok())
    } else {
        ("● ", pal.vio())
    };
    let right = if accepted {
        (format!("accepted {at}").trim_end().to_owned(), pal.line())
    } else {
        ("nothing changed yet".to_owned(), pal.vio())
    };
    blocks.push(Block::Frame(FrameBlock {
        edge: if accepted { pal.rule } else { pal.vio },
        fill: (!accepted).then(|| Wash::or((Hue::Vio, 0.22), (Hue::Vio, 0.03), pal.faint(Hue::Vio), pal)),
        title: vec![
            (mark.to_owned(), style),
            ("plan".to_owned(), pal.ink_bold()),
            (format!("  {count} {word}"), pal.soft()),
        ],
        right: vec![right],
        rows: lines.into_iter().map(|segs| FrameRow { segs, bg: None }).collect(),
        sweep: None,
    }));
}

/// The words, the steps and the check, with the rows and cells the files are at.
fn body(plan: &Plan, inner: usize, pal: Palette) -> (Vec<Segs>, Vec<Spot>) {
    let mut lines = wrap_segs(&[(plan.say.trim().to_owned(), pal.text())], inner, 0, pal);
    lines.push(Vec::new());
    let mut spots = Vec::new();
    let digits = plan.steps.len().to_string().len();
    let files = plan.steps.iter().filter_map(|step| step.file.as_deref());
    let widest = files.map(|file| file.chars().count()).max().unwrap_or(0).min(FILE);
    let taken = if inner >= WIDE && widest > 0 { widest + 2 } else { 0 };
    for (number, step) in (1..).zip(&plan.steps) {
        let room = inner.saturating_sub(digits + 2 + taken);
        for (index, line) in wrap_segs(&[(step.text.trim().to_owned(), pal.ink())], room, 0, pal)
            .into_iter()
            .enumerate()
        {
            let lead = if index == 0 {
                format!("{number:>digits$}  ")
            } else {
                " ".repeat(digits + 2)
            };
            let mut left = vec![(lead, pal.vio())];
            left.extend(line);
            let mut right = Vec::new();
            if let (0, 1.., Some(file)) = (index, taken, &step.file) {
                let length = file.chars().count();
                let from = inner.saturating_sub(length).max(seg_len(&left) + 1);
                spots.push((lines.len(), from, length, format!("files:open:{file}")));
                right.push((file.clone(), pal.cyan()));
            }
            lines.push(lr(left, right, inner, pal));
        }
    }
    lines.push(Vec::new());
    let mut lead = Some((CHECKED.to_owned(), pal.dim()));
    for line in wrap_segs(
        &[(plan.check.trim().to_owned(), pal.ink())],
        inner.saturating_sub(CHECKED.len()),
        0,
        pal,
    ) {
        let mut segs = vec![lead.take().unwrap_or_else(|| (" ".repeat(CHECKED.len()), pal.text()))];
        segs.extend(line);
        lines.push(segs);
    }
    (lines, spots)
}

fn buttons(inner: usize, pal: Palette) -> Segs {
    let mut out = Segs::new();
    for (index, (key, word)) in BUTTONS.into_iter().enumerate() {
        if index == 0 {
            out.extend(primary(&format!(" {key}  {word} "), pal));
            out.push((" ".to_owned(), pal.text()));
            continue;
        }
        out.extend([
            (" ".to_owned(), pal.text()),
            (format!(" {key} "), cap_style(pal)),
            (" ".to_owned(), pal.text()),
            (word.to_owned(), pal.dim()),
            (" ".to_owned(), pal.text()),
        ]);
    }
    if inner >= ONE_ROW {
        out.push((format!("  {HINT}"), pal.dim()));
    }
    out
}

const AWAY: &str = "plan put away, nothing was changed";
const SHOW: &str = "show";

fn put_away(at: &str, width: usize, pal: Palette) -> Segs {
    let left = vec![
        (dot(pal).to_owned(), pal.line()),
        (" ".to_owned(), pal.text()),
        (AWAY.to_owned(), pal.soft()),
        ("   ".to_owned(), pal.text()),
        (SHOW.to_owned(), pal.ink().add_modifier(Modifier::UNDERLINED)),
        (" ".to_owned(), pal.text()),
    ];
    lr(left, vec![(at.to_owned(), pal.line())], width, pal)
}

fn dot(pal: Palette) -> &'static str {
    if pal.is_lit() { " · " } else { "·" }
}

/// Where a plan can be clicked, in the rows and cells of the item.
pub(super) fn spots(item: &TranscriptItem, width: usize, pal: Palette) -> Vec<Spot> {
    let TranscriptItem::Plan { id, plan, state, .. } = item else {
        return Vec::new();
    };
    if *state == PlanState::PutAway {
        let from = dot(pal).chars().count() + 1 + AWAY.len() + 2;
        return vec![(0, from, SHOW.len() + 2, format!("plan:show:{id}"))];
    }
    let inner = width.saturating_sub(4).max(1);
    let (lines, mut spots) = body(plan, inner, pal);
    if *state == PlanState::Open {
        let mut x = 0;
        for (key, word) in BUTTONS {
            let length = key.len() + word.len() + 4 + usize::from(x > 0);
            spots.push((lines.len() + 1, x, length, format!("plan:{key}")));
            x += length + usize::from(x == 0);
        }
    }
    // Inside the frame, a row down and two cells in.
    for (row, x, ..) in &mut spots {
        *row += 1;
        *x += 2;
    }
    spots
}

/// Draws the line that says in which mode an accepted plan is built.
pub(super) fn render_building(blocks: &mut Vec<Block>, at: &str, mode: PermissionMode, ctx: &RenderCtx, pal: Palette) {
    let sign = if pal.is_lit() { " → " } else { "→" };
    let left = vec![
        (sign.to_owned(), pal.badge(Hue::Acc, 0.26, pal.acc())),
        (" ".to_owned(), pal.text()),
        (format!("mode · Plan → {}", modes::spec(mode).name), pal.soft()),
    ];
    let at = if ctx.timestamps { at } else { "" };
    blocks.push(plain(lr(left, vec![(at.to_owned(), pal.line())], ctx.w, pal)));
}

/// Draws the steps of an accepted plan and how far they are.
pub(super) fn render_todo(
    blocks: &mut Vec<Block>,
    at: &str,
    steps: &[TodoItem],
    motion: Motion,
    ctx: &RenderCtx,
    pal: Palette,
) {
    let inner = ctx.w.saturating_sub(4).max(1);
    let mut rows = Vec::new();
    for step in steps {
        let (mark, style) = match step.status {
            TodoStatus::Done => (("✓ ".to_owned(), pal.ok()), pal.dim()),
            TodoStatus::InProgress => (
                (format!("{} ", spin_glyph(motion, ctx.tick_ms)), pal.acc()),
                pal.ink_bold(),
            ),
            TodoStatus::Pending => (("○ ".to_owned(), pal.line()), pal.text()),
        };
        let mut lead = Some(mark);
        for line in wrap_segs(&[(step.text.trim().to_owned(), style)], inner.saturating_sub(2), 0, pal) {
            let mut segs = vec![lead.take().unwrap_or_else(|| ("  ".to_owned(), pal.text()))];
            segs.extend(line);
            rows.push(FrameRow { segs, bg: None });
        }
    }
    let done = steps.iter().filter(|step| step.status == TodoStatus::Done).count();
    blocks.push(Block::Frame(FrameBlock {
        edge: pal.edge(Hue::Vio),
        fill: Some(pal.faint(Hue::Vio).into()),
        title: vec![
            ("✓".to_owned(), pal.vio()),
            (" todo".to_owned(), pal.ink_bold()),
            (format!("  {done} of {}", steps.len()), pal.soft()),
        ],
        right: if ctx.timestamps {
            vec![(at.to_owned(), pal.line())]
        } else {
            Vec::new()
        },
        rows,
        sweep: None,
    }));
}
