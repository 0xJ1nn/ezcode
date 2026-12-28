//! What the side panel gets to know.

use serde_json::json;

use ez_protocol::{ChangedFile, Event, FileDiff, FileKind, SessionAction, TokenUsage, UiAction, UiUpdate};

use super::{Test, opened};

#[test]
fn the_cards_know_what_is_to_be_done_and_how_much_the_model_holds() {
    let mut test = opened();
    test.window.click("session-a");
    let usage = TokenUsage {
        input_tokens: 200,
        output_tokens: 50,
        cache_read_tokens: 130,
        cache_write_tokens: 0,
    };
    test.says([
        UiUpdate::Event(Event::ToolCall {
            session_id: "a".to_owned(),
            call_id: "c-1".to_owned(),
            name: "todo".to_owned(),
            input: json!({"items": [{"text": "Add retries", "status": "in_progress"}]}),
        }),
        UiUpdate::Event(Event::MessageDone {
            session_id: "a".to_owned(),
            message_id: "m-1".to_owned(),
            usage,
            truncated: false,
        }),
    ]);
    let window = &test.window.state;
    assert_eq!(window.tale.facts.todo.len(), 1);
    assert_eq!((window.tale.facts.held, window.room), (380, Some(1000)));
}

#[test]
fn a_file_opens_with_what_changed_in_it_and_follows_the_session() {
    let mut test = opened();
    test.window.click("session-a");
    let file = |path: &str| ChangedFile {
        path: path.to_owned(),
        kind: FileKind::Modified,
        added: 20_000,
        removed: 0,
    };
    let changed = |path: &str| {
        UiUpdate::Event(Event::FilesChanged {
            session_id: "a".to_owned(),
            files: vec![file(path)],
        })
    };
    let asks = |test: &Test| {
        let list = UiAction::Session("a".to_owned(), SessionAction::ListChanges);
        test.asked().iter().filter(|asked| **asked == list).count()
    };
    test.says([changed("src/retry.rs")]);
    assert_eq!(asks(&test), 0, "nobody reads it yet");
    test.window.click("file-src/retry.rs");
    test.frames();
    assert_eq!(asks(&test), 1);
    let lines: String = (0..20_000).map(|line| format!("+line {line}\n")).collect();
    test.says([UiUpdate::Changes(
        "a".to_owned(),
        vec![FileDiff {
            file: file("src/retry.rs"),
            diff: format!("@@ -0,0 +1,20000 @@\n{lines}"),
            changed_outside: false,
        }],
    )]);
    let said = test.window.accessibility_json().to_string();
    assert!(
        said.contains("line 3") && !said.contains("line 9999"),
        "only what is in view is built"
    );
    test.says([changed("src/retry.rs")]);
    assert_eq!(asks(&test), 1, "a change while it is open is looked up");
}
