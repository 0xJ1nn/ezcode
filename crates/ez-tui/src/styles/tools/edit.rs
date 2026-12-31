//! Edit and diff tool view construction.

use crate::kit::{DiffLine, DiffRow, diff_rows};
use crate::styles::tools::{Mark, Surface, Tone, ToolLine, ToolView, output_lines};
use crate::theme::Hue;

/// How far an edit is, and whether its output is opened.
#[derive(Clone, Copy)]
pub(super) struct EditLook {
    pub(super) run: bool,
    pub(super) failed: bool,
    pub(super) open: bool,
}

pub(super) fn edit_view(
    name: &str,
    arg: &str,
    output: Option<&str>,
    look: EditLook,
    d: Option<String>,
    t: Option<String>,
) -> ToolView {
    let rows: Vec<DiffLine> = diff_rows(output.unwrap_or_default())
        .into_iter()
        .filter_map(|row| match row {
            DiffRow::Line(line) => Some(line),
            DiffRow::Hunk(_) => None,
        })
        .collect();
    let changed = |sign| rows.iter().filter(|row| row.sign == sign).count() as u32;
    let (add, del) = (changed('+'), changed('-'));
    let is_diff = add + del > 0 && !look.failed;
    let lines = if is_diff {
        rows.iter().map(diff_line).collect()
    } else {
        output_lines(
            &output.map(|text| text.lines().collect::<Vec<_>>()).unwrap_or_default(),
            look.open,
        )
    };
    ToolView {
        hue: if look.failed { Hue::Err } else { Hue::Acc },
        mark: if look.run {
            Mark::Run
        } else if look.failed {
            Mark::Fail
        } else {
            Mark::Ok
        },
        verb: name.to_owned(),
        arg: arg.to_owned(),
        arg_hue: Some(Hue::Cyan),
        add: is_diff.then_some(add),
        del: is_diff.then_some(del),
        result: None,
        d,
        t,
        run: look.run,
        lines,
        foldable: output.is_some(),
        link: is_diff.then_some(("full diff", "diff")),
    }
}

fn diff_line(row: &DiffLine) -> ToolLine {
    let (tone, bg) = match row.sign {
        '+' => (Tone::Add, Some(Surface::Tint(Hue::Add))),
        '-' => (Tone::Del, Some(Surface::Tint(Hue::Del))),
        _ => (Tone::Soft, None),
    };
    let sign = if row.sign == '-' { '−' } else { row.sign };
    let number = row.new.or(row.old).map_or_else(String::new, |n| n.to_string());
    ToolLine {
        segs: vec![
            (format!("{number:>3}"), if bg.is_some() { tone } else { Tone::Line }),
            (format!("  {sign} "), tone),
            (row.text.clone(), tone),
        ],
        bg,
        code: row.sign != '-',
    }
}
