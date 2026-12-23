//! Error and permission-approval frames in the transcript.

use crate::kit::{Block, FrameBlock, FrameRow, Segs, Wash, cap_style, primary};
use crate::prompt::wrap::wrap;
use crate::screens::transcript_items::role_badge;
use crate::store::PendingApproval;
use crate::theme::{Hue, Palette};

pub(super) fn render_error(blocks: &mut Vec<Block>, message: &str, retryable: bool, width: usize, pal: Palette) {
    let title = vec![("✗ ".to_owned(), pal.err()), ("error".to_owned(), pal.ink_bold())];
    let wrapped = wrap(message, 0, width.saturating_sub(4).max(8));
    let mut rows: Vec<FrameRow> = wrapped
        .lines
        .into_iter()
        .map(|line| FrameRow {
            segs: vec![(line, pal.soft())],
            bg: None,
        })
        .collect();
    if retryable {
        rows.push(FrameRow {
            segs: Vec::new(),
            bg: None,
        });
        rows.push(FrameRow {
            segs: retry_chips(pal),
            bg: None,
        });
    }
    blocks.push(Block::Frame(FrameBlock {
        edge: pal.err,
        fill: Some(Wash::or((Hue::Err, 0.22), (Hue::Vio, 0.03), pal.faint(Hue::Err), pal)),
        title,
        right: Vec::new(),
        rows,
        sweep: None,
    }));
}

fn retry_chips(pal: Palette) -> Segs {
    let mut out = primary(" r retry now ", pal);
    out.extend([
        (" ".to_owned(), pal.text()),
        (" m ".to_owned(), cap_style(pal)),
        (" ".to_owned(), pal.text()),
        ("switch model".to_owned(), pal.dim()),
        (" ".to_owned(), pal.text()),
    ]);
    out
}

/// Lines of a command or an edit shown before the question is opened.
const PREVIEW: usize = 6;

/// Draws the open question. Nothing it would do is cut off without saying so.
pub(super) fn render_approval(blocks: &mut Vec<Block>, ask: &PendingApproval, cwd: &str, width: usize, pal: Palette) {
    let title = vec![
        ("● ".to_owned(), pal.acc()),
        ("solo".to_owned(), pal.ink_bold()),
        ("  ".to_owned(), pal.text()),
        (" builder ".to_owned(), role_badge(pal)),
        ("  needs you".to_owned(), pal.acc_bold()),
    ];
    let question = &ask.question;
    let verb = format!("wants to {} ", question.verb);
    let indent = verb.chars().count();
    let room = width.saturating_sub(indent + 6).max(8);
    let mut lines: Vec<Segs> = wrap(&question.target, 0, room)
        .lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let lead = if index == 0 { verb.clone() } else { " ".repeat(indent) };
            vec![
                (lead, pal.soft()),
                (format!(" {} ", line.trim_end()), pal.ink_bold().bg(pal.s3)),
            ]
        })
        .collect();
    for line in &question.detail {
        let style = match line.as_bytes().first() {
            Some(b'+') => pal.ok(),
            Some(b'-') => pal.err(),
            _ => pal.text(),
        };
        let wrapped = wrap(line, 0, width.saturating_sub(4).max(8));
        lines.extend(wrapped.lines.into_iter().map(|part| vec![(part, style)]));
    }
    let hidden = if ask.open {
        0
    } else {
        lines.len().saturating_sub(PREVIEW)
    };
    lines.truncate(lines.len() - hidden);
    if hidden > 0 {
        let word = if hidden == 1 { "line" } else { "lines" };
        lines.push(vec![(format!("… {hidden} more {word}, d shows them"), pal.warn())]);
    }
    let place = if question.untrusted {
        "untrusted content · always asks".to_owned()
    } else {
        format!("in {cwd}")
    };
    lines.push(vec![(place, pal.dim())]);
    lines.push(Vec::new());
    lines.push(approval_chips(question.untrusted, pal));
    blocks.push(Block::Frame(FrameBlock {
        edge: pal.acc,
        fill: Some(Wash::or((Hue::Acc, 0.3), (Hue::Vio, 0.03), pal.tint(Hue::Acc), pal)),
        title,
        right: Vec::new(),
        rows: lines.into_iter().map(|segs| FrameRow { segs, bg: None }).collect(),
        sweep: None,
    }));
}

/// Where each answer sits in the row of buttons, as the cells it covers and its letter.
pub(super) fn answer_spans(untrusted: bool) -> Vec<(u16, u16, &'static str)> {
    let mut x = 0;
    ANSWERS
        .iter()
        .filter(|(letter, ..)| !(untrusted && *letter == "a"))
        .map(|(letter, word, gap)| {
            let len = (letter.len() + word.len() + 3) as u16;
            let span = (x, len, *letter);
            x += len + gap;
            span
        })
        .collect()
}

/// The answers: letter, word and the gap after it. The first is the filled button.
const ANSWERS: [(&str, &str, u16); 4] = [
    ("y", "allow once", 1),
    ("a", "always", 1),
    ("n", "no", 1),
    ("d", "details", 1),
];

fn approval_chips(untrusted: bool, pal: Palette) -> Segs {
    let mut out = Vec::new();
    for (letter, word, gap) in ANSWERS {
        if untrusted && letter == "a" {
            continue;
        }
        if letter == "y" {
            out.extend(primary(&format!(" {letter} {word} "), pal));
        } else {
            out.push((format!(" {letter} "), cap_style(pal)));
            out.push((format!(" {word}"), pal.dim()));
        }
        out.push((" ".repeat(usize::from(gap)), pal.text()));
    }
    out
}
