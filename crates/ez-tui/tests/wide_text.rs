//! Wide glyphs take two cells and never eat the text after them.

use ez_core::Look;
use ez_protocol::ModelId;
use ez_tui::kit::{clip, pad, put_center, put_right, put_str};
use ez_tui::prompt::wrap::{cells, char_width, wrap};
use ez_tui::store::{AppState, Screen, TranscriptItem};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

mod frame;

fn row(buf: &Buffer) -> String {
    (0..buf.area.width)
        .map(|x| buf.cell((x, 0)).map_or(" ", |cell| cell.symbol()).to_owned())
        .collect()
}

#[test]
fn put_str_keeps_ascii_after_cjk_and_emoji() {
    let mut buf = Buffer::empty(Rect::new(0, 0, 32, 1));
    let rocket = '\u{1F680}';
    let text = format!("A本B語C{rocket}D end");
    let end = put_str(&mut buf, 0, 0, 30, &text, Style::default());
    assert_eq!(end, cells(&text) as u16);
    assert_eq!(cells(&text), 14);
    let row = row(&buf);
    assert!(row.contains(&format!("A本 B語 C{rocket} D end")), "{row:?}");
    for ch in ['A', 'B', 'C', 'D', 'e', 'n', 'd'] {
        assert!(row.contains(ch), "missing {ch}: {row:?}");
    }
    assert_eq!(buf.cell((1, 0)).map(|cell| cell.symbol()), Some("本"));
    assert_eq!(
        buf.cell((7, 0)).map(|cell| cell.symbol()),
        Some(rocket.to_string().as_str())
    );
}

#[test]
fn wide_text_clips_at_column_boundary_without_panic() {
    for width in 0_u16..=8 {
        for x in 0_u16..8 {
            let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
            let end = put_str(&mut buf, x, 0, width, "日本A", Style::default());
            assert!(end <= 8, "x={x} width={width} end={end}");
        }
    }
    let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
    // A wide glyph that does not fit at the last cell is skipped cleanly.
    let end = put_str(&mut buf, 9, 0, 5, "日本", Style::default());
    assert_eq!(end, 9);
    assert_eq!(buf.cell((9, 0)).map(|cell| cell.symbol()), Some(" "));
    let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
    let end = put_str(&mut buf, 0, 0, 9, "12345678日本", Style::default());
    assert_eq!(end, 8);
    assert_eq!(row(&buf), "12345678  ");
}

#[test]
fn alignment_helpers_measure_display_cells() {
    let mut buf = Buffer::empty(Rect::new(0, 0, 12, 1));
    put_right(&mut buf, 10, 0, &[("日本", Style::default())]);
    assert_eq!(buf.cell((6, 0)).map(|cell| cell.symbol()), Some("日"));
    assert_eq!(buf.cell((8, 0)).map(|cell| cell.symbol()), Some("本"));

    let mut buf = Buffer::empty(Rect::new(0, 0, 12, 1));
    put_center(&mut buf, 0, 10, 0, &[("日本", Style::default())]);
    assert_eq!(buf.cell((3, 0)).map(|cell| cell.symbol()), Some("日"));
    assert_eq!(buf.cell((5, 0)).map(|cell| cell.symbol()), Some("本"));
    assert_eq!(char_width('日'), 2);
    assert_eq!(cells(&pad("本", 3)), 3);
    assert_eq!(pad("日本", 3), "日 ");
    assert_eq!(cells(&clip("A本B", 3)), 2);
    assert_eq!(clip("日本", 2), "…");
}

#[test]
fn combining_marks_and_joined_emoji_stay_in_one_glyph() {
    let combining = "e\u{301}";
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
    let heart = "\u{2764}\u{FE0F}";
    let wave = "\u{1F44B}\u{1F3FD}";
    assert_eq!(cells(combining), 1);
    assert_eq!(cells(family), 2);
    assert_eq!(cells(heart), 2);
    assert_eq!(cells(wave), 2);
    let mut buf = Buffer::empty(Rect::new(0, 0, 20, 1));
    let text = format!("{combining} {family} {heart} {wave}");
    let end = put_str(&mut buf, 0, 0, 20, &text, Style::default());
    assert_eq!(end, cells(&text) as u16);
    assert_eq!(buf.cell((0, 0)).map(|cell| cell.symbol()), Some(combining));
    assert!(row(&buf).contains(family));
    assert!(row(&buf).contains(heart));
    assert!(row(&buf).contains(wave));

    let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
    put_str(&mut buf, 0, 0, 10, "日本", Style::default());
    put_str(&mut buf, 1, 0, 10, "A", Style::default());
    assert_eq!(buf.cell((0, 0)).map(|cell| cell.symbol()), Some(" "));
    assert_eq!(buf.cell((1, 0)).map(|cell| cell.symbol()), Some("A"));
}

#[test]
fn wrapping_keeps_joined_and_decorated_emoji_whole() {
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
    let heart = "\u{2764}\u{FE0F}";
    let wave = "\u{1F44B}\u{1F3FD}";
    let text = format!("aaaa {family} bbbb {heart} cccc {wave}");
    let wrapped = wrap(&text, 0, 6);
    let family_lines: Vec<&String> = wrapped.lines.iter().filter(|line| line.contains(family)).collect();
    assert_eq!(family_lines.len(), 1, "{:?}", wrapped.lines);
    for line in &wrapped.lines {
        assert!(cells(line) <= 6, "{line:?}");
        if line.contains('\u{2764}') {
            assert!(line.contains(heart), "a heart keeps its variation selector: {line:?}");
        }
        if line.contains('\u{1F44B}') {
            assert!(line.contains(wave), "a wave keeps its skin tone: {line:?}");
        }
        assert!(!line.contains('\u{200D}') || line.contains(family), "{line:?}");
    }
}

#[test]
fn wide_titles_and_tabs_keep_the_text_after_them() {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/demo", model);
    state.look = Look::Void;
    let rocket = '\u{1F680}';
    state.view.title = format!("修复A本B語C{rocket}D end");
    state.view.transcript = vec![TranscriptItem::User {
        id: "m-1".to_owned(),
        at: "14:02".to_owned(),
        text: "hello".to_owned(),
        steer: false,
    }];
    let rows = frame::rows(&mut state, 120, 40);
    let tabs = rows[1].clone();
    assert!(
        tabs.contains("A") && tabs.contains("B") && tabs.contains("C") && tabs.contains("D end"),
        "{tabs}"
    );
}

#[test]
fn hidden_characters_never_reach_the_terminal() {
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/demo", model);
    state.look = Look::Void;
    state.view.id = "s-1".to_owned();
    state.view.transcript = vec![TranscriptItem::Reply {
        at: "14:02".to_owned(),
        text: format!("AAA\u{202e}\u{61c}XYZ {family}"),
    }];
    let backend = ratatui::backend::TestBackend::new(120, 40);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal opens");
    terminal
        .draw(|frame| {
            let area = frame.area();
            ez_tui::screens::render(frame.buffer_mut(), area, &mut state);
        })
        .expect("frame draws");
    let buffer = terminal.backend().buffer();
    assert!(
        !buffer
            .content
            .iter()
            .any(|cell| cell.symbol().chars().any(ez_core::is_hidden)),
        "a hidden character reached a cell"
    );
    let shown: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
    assert!(shown.contains(family), "joined emoji was split: {shown:?}");
}
