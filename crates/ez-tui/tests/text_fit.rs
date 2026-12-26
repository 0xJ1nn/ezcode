//! Wide text, long output lines and clipped text keep what says they were cut.

use crossterm::event::{KeyCode, KeyEvent};
use ez_core::ThinkingStyle;
use ez_models::ModelEntry;
use ez_protocol::{Event, ModelId};
use ez_tui::commands::CommandId;
use ez_tui::input::handle_key;
use ez_tui::preferences::PREFERENCES;
use ez_tui::store::{AppState, Screen, TranscriptItem};

mod frame;

fn model() -> ModelId {
    ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    }
}

fn session() -> AppState {
    AppState::new(Screen::Session, "~/checkout", model())
}

fn replied(text: &str) -> AppState {
    let mut state = session();
    state.view.transcript.push(TranscriptItem::Reply {
        at: String::new(),
        text: text.to_owned(),
    });
    state
}

fn wide_text() -> String {
    let cjk = (0..60).filter_map(|n| char::from_u32(0x4E00 + n));
    let emoji = [0x1F600, 0x1F680, 0x1F31F, 0x1F389, 0x1F525, 0x1F9EA, 0x1F4E6, 0x1F9ED]
        .into_iter()
        .filter_map(char::from_u32);
    cjk.chain(emoji).collect()
}

#[test]
fn wide_text_survives_every_markdown_shape_at_60_and_80() {
    let text = wide_text();
    let notes = [
        text.clone(),
        format!("- {text}"),
        format!("| col |\n|---|\n| {text} |"),
        format!("```\n{text}\n```"),
    ];
    for (kind, note) in notes.iter().enumerate() {
        for width in [60_u16, 80] {
            let mut state = replied(note);
            let screen = frame::rows(&mut state, width, 80).join("\n");
            for ch in text.chars() {
                assert_eq!(
                    screen.matches(ch).count(),
                    1,
                    "shape {kind} at {width}: missing {ch}\n{screen}"
                );
            }
        }
    }
}

#[test]
fn every_tool_style_marks_a_cut_output_line_with_an_ellipsis() {
    let output = format!("{}TAIL", "A".repeat(160));
    for entry in ez_tui::styles::tools::STYLES.all {
        let mut state = session();
        state.styles.tools = entry.choice;
        state.view.transcript.push(TranscriptItem::Tool {
            call_id: "c-1".to_owned(),
            name: "shell".to_owned(),
            arg: "cat file.txt".to_owned(),
            output: Some(output.clone()),
            failed: false,
            started_ms: 0,
            ended_ms: Some(100),
            open: false,
        });
        let rows = frame::rows(&mut state, 60, 30);
        let row = rows
            .iter()
            .find(|row| row.contains("AAAAAAAA"))
            .cloned()
            .unwrap_or_default();
        assert!(row.contains('…'), "{:?}: {row}", entry.choice);
        assert!(!row.contains("TAIL"), "{:?}: {row}", entry.choice);
    }
}

#[test]
fn quick_start_clips_the_folder_and_model_with_an_ellipsis() {
    let mut state = AppState::new(Screen::QuickStart, "/work", model());
    state.view.cwd = "/srv/projects/a-really-long-folder-name-with-more/checkout".to_owned();
    state.view.model = ModelId {
        provider: "provider-with-a-long-name".to_owned(),
        id: "model-with-a-very-long-id".to_owned(),
    };
    let rows = frame::rows(&mut state, 60, 24);
    let ready = rows
        .iter()
        .find(|row| row.contains("ez is ready in"))
        .cloned()
        .unwrap_or_default();
    assert!(ready.contains('…'), "{ready}");
    let value = rows
        .iter()
        .find(|row| row.contains("model"))
        .cloned()
        .unwrap_or_default();
    assert!(value.contains('…'), "{value}");
}

#[test]
fn home_clips_a_long_place_line_with_an_ellipsis() {
    let mut state = AppState::new(Screen::Home, "/work", model());
    state.view.cwd = "/srv/projects/a-really-long-folder-name-with-more/checkout".to_owned();
    state.view.branch = Some("feature/a-very-long-branch-name".to_owned());
    let rows = frame::rows(&mut state, 60, 24);
    let place = rows
        .iter()
        .find(|row| row.contains("/srv/projects"))
        .cloned()
        .unwrap_or_default();
    assert!(place.contains('…'), "{place}");
}

#[test]
fn help_command_descriptions_end_with_an_ellipsis_when_cut() {
    let mut state = AppState::new(Screen::Keys, "~/checkout", model());
    state.screen = Screen::Keys;
    state.tab = 0;
    let rows = frame::rows(&mut state, 60, 30);
    let row = rows
        .iter()
        .find(|row| row.contains("undo files"))
        .cloned()
        .unwrap_or_default();
    assert!(row.contains('…'), "{row}");
}

#[test]
fn settings_style_notes_end_with_an_ellipsis_when_cut() {
    let mut state = AppState::new(Screen::Settings, "~/checkout", model());
    state.styles.thinking = ThinkingStyle::Fading;
    state.selected = PREFERENCES.len() + 4;
    let rows = frame::rows(&mut state, 60, 30);
    let row = rows
        .iter()
        .find(|row| row.contains("Only the last three"))
        .cloned()
        .unwrap_or_default();
    assert!(row.contains('…'), "{row}");
}

#[test]
fn doctor_paths_end_with_an_ellipsis_when_cut() {
    let mut state = AppState::new(Screen::Doctor, "~/checkout", model());
    state.screen = Screen::Doctor;
    state.doctor_rows = vec![(
        "setup".to_owned(),
        "config".to_owned(),
        "pass",
        "/srv/config/ezcode/a-long-config-name.jsonc".to_owned(),
    )];
    let rows = frame::rows(&mut state, 60, 24);
    let row = rows
        .iter()
        .find(|row| row.contains("/srv/config"))
        .cloned()
        .unwrap_or_default();
    assert!(row.contains('…'), "{row}");
}

fn entry(n: usize) -> ModelEntry {
    ModelEntry {
        provider: "acme".to_owned(),
        id: format!("model-{n:05}"),
        label: format!("Model {n}"),
        address: None,
        format: None,
        context_window: 1_000,
        input_per_million: None,
        output_per_million: None,
        cache_read_per_million: None,
        cache_write_per_million: None,
        local: false,
        supports_tools: true,
        max_input: None,
        reads_images: None,
        max_output: None,
        thinks: ez_models::Thinks::default(),
    }
}

#[test]
fn a_long_model_count_ends_with_an_ellipsis_at_60_columns() {
    let mut state = AppState::new(Screen::Onboarding, "~/checkout", model());
    state.screen = Screen::Onboarding;
    state.tab = 1;
    state.catalog.merge((0..10_000).map(entry).collect());
    let rows = frame::rows(&mut state, 60, 30);
    let row = rows
        .iter()
        .find(|row| row.contains("10000"))
        .cloned()
        .unwrap_or_default();
    assert!(row.contains('…'), "{row}");
}

#[test]
fn a_long_find_query_keeps_the_count_and_escape() {
    let mut state = session();
    state
        .view
        .transcript
        .push(TranscriptItem::note("note 5 calls markPaid here"));
    state.run_command(CommandId::Find);
    for ch in "note 5 calls markPaid here".chars() {
        handle_key(&mut state, KeyEvent::from(KeyCode::Char(ch)));
    }
    let screen = frame::rows(&mut state, 60, 30).join("\n");
    assert!(screen.contains("1 of 1") && screen.contains("esc"), "{screen}");
}

#[test]
fn a_long_notice_wraps_so_its_reason_is_readable() {
    let mut state = session();
    state.view.id = "s-1".to_owned();
    state.apply_event(Event::SessionRetrying {
        session_id: "s-1".to_owned(),
        message: format!("{} ENDMARKER", "a long reason that does not fit on one line ".repeat(2)),
        attempt: 1,
        wait_ms: 1_000,
    });
    let screen = frame::rows(&mut state, 60, 30).join("\n");
    assert!(screen.contains("ENDMARKER"), "{screen}");
}

#[test]
fn help_says_tab_completes_a_command_or_a_file_name() {
    let mut state = AppState::new(Screen::Keys, "~/checkout", model());
    state.screen = Screen::Keys;
    state.tab = 1;
    let screen = frame::rows(&mut state, 120, 40).join("\n");
    assert!(screen.contains("complete a command or a file name"), "{screen}");
}
