//! Error and permission-approval frames in the transcript.

use ratatui::style::Modifier;

use crate::kit::{Block, FrameBlock, FrameRow, Segs};
use crate::theme::{Hue, Palette};

pub(super) fn render_error(blocks: &mut Vec<Block>, message: &str, retryable: bool, pal: Palette) {
    let title = vec![("✗ ".to_owned(), pal.err()), ("error".to_owned(), pal.ink_bold())];
    let mut rows = vec![FrameRow {
        segs: vec![(message.to_owned(), pal.soft())],
        bg: None,
    }];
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
        fill: Some(pal.faint(Hue::Err)),
        title,
        right: Vec::new(),
        rows,
        sweep: None,
    }));
}

fn retry_chips(pal: Palette) -> Segs {
    vec![
        (" r retry now ".to_owned(), pal.acc_rev().add_modifier(Modifier::BOLD)),
        (" ".to_owned(), pal.text()),
        (" m ".to_owned(), pal.ink().bg(pal.s3)),
        (" ".to_owned(), pal.text()),
        ("switch model".to_owned(), pal.dim()),
        (" ".to_owned(), pal.text()),
    ]
}

pub(super) fn render_approval(blocks: &mut Vec<Block>, summary: &str, untrusted: bool, pal: Palette) {
    let title = vec![
        ("● ".to_owned(), pal.acc()),
        ("solo".to_owned(), pal.ink_bold()),
        ("  ".to_owned(), pal.text()),
        (" builder ".to_owned(), pal.acc().bg(pal.tint(Hue::Acc))),
        ("  needs you".to_owned(), pal.acc_bold()),
    ];
    let right = vec![("waiting 0:00".to_owned(), pal.acc())];
    let mut rows = vec![FrameRow {
        segs: vec![
            ("wants to run ".to_owned(), pal.soft()),
            (format!(" {summary} "), pal.ink_bold().bg(pal.s3)),
        ],
        bg: None,
    }];
    if untrusted {
        rows.push(FrameRow {
            segs: vec![("untrusted content · always asks".to_owned(), pal.dim())],
            bg: None,
        });
    }
    rows.push(FrameRow {
        segs: Vec::new(),
        bg: None,
    });
    rows.push(FrameRow {
        segs: approval_chips(untrusted, pal),
        bg: None,
    });
    blocks.push(Block::Frame(FrameBlock {
        edge: pal.acc,
        fill: Some(pal.tint(Hue::Acc)),
        title,
        right,
        rows,
        sweep: None,
    }));
}

fn approval_chips(untrusted: bool, pal: Palette) -> Segs {
    let mut out = vec![
        (" y allow once ".to_owned(), pal.acc_rev().add_modifier(Modifier::BOLD)),
        (" ".to_owned(), pal.text()),
    ];
    if !untrusted {
        out.push((" a ".to_owned(), pal.ink().bg(pal.s3)));
        out.push((" ".to_owned(), pal.text()));
        out.push(("always".to_owned(), pal.dim()));
        out.push((" ".to_owned(), pal.text()));
    }
    out.push((" n ".to_owned(), pal.ink().bg(pal.s3)));
    out.push((" ".to_owned(), pal.text()));
    out.push(("no".to_owned(), pal.dim()));
    out.push((" ".to_owned(), pal.text()));
    out.push((" d ".to_owned(), pal.ink().bg(pal.s3)));
    out.push((" ".to_owned(), pal.text()));
    out.push(("details".to_owned(), pal.dim()));
    out.push((" ".to_owned(), pal.text()));
    out
}
