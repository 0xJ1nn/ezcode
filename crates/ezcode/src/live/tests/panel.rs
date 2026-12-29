//! What the side panel gets to know.

use serde_json::json;

use ez_protocol::{
    ChangedFile, Commit, Commits, Cost, Doing, Event, FileDiff, FileKind, SessionAction, Spend, TokenUsage, UiAction,
    UiUpdate,
};

use super::{Test, opened};
use crate::board::Widget;
use crate::panel::View;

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
            model: None,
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

#[test]
fn a_commit_is_asked_of_the_session_and_leaves_what_you_were_typing() {
    let mut test = opened();
    test.window.click("session-a");
    let branch = |name: Option<&str>| UiUpdate::Branch("a".to_owned(), name.map(str::to_owned));
    let has_button = |test: &Test| test.window.accessibility_json().to_string().contains("\"Commit\"");
    test.says([branch(None)]);
    assert!(!has_button(&test), "a project without git has nothing to commit to");
    test.says([branch(Some("main"))]);
    assert!(has_button(&test));
    test.asked();

    test.window.click("commit");
    test.frames();
    test.window.click("wish-Commit");
    test.frames();
    assert_eq!(test.asked(), [], "no file changed yet");
    let file = ChangedFile {
        path: "a.rs".to_owned(),
        kind: FileKind::Added,
        added: 1,
        removed: 0,
    };
    test.says([UiUpdate::Event(Event::FilesChanged {
        session_id: "a".to_owned(),
        files: vec![file],
    })]);
    test.types("And then");
    test.window.click("commit");
    test.frames();
    test.window.click("wish-Commit and push");
    test.frames();
    let asked = test.asked();
    let words = asked.iter().find_map(|action| match action {
        UiAction::Session(_, SessionAction::Prompt(words)) => Some(words.as_str()),
        _ => None,
    });
    assert!(words.is_some_and(|words| words.contains("Then push the branch")));
    assert_eq!(test.window.state.typed.text, "And then");
}

#[test]
fn the_files_of_the_project_open_in_the_panel() {
    let mut test = opened();
    test.window.click("session-a");
    let file = ChangedFile {
        path: "src/retry.rs".to_owned(),
        kind: FileKind::Added,
        added: 1,
        removed: 0,
    };
    test.says([UiUpdate::Event(Event::FilesChanged {
        session_id: "a".to_owned(),
        files: vec![file.clone()],
    })]);
    test.asked();
    test.window.click("tab-Files");
    test.frames();
    let asks = |action| UiAction::Session("a".to_owned(), action);
    assert_eq!(
        test.asked(),
        [asks(SessionAction::ListFiles), asks(SessionAction::ListChanges)]
    );

    let files = ["docs/a.md", "src/main.rs", "src/retry.rs"].map(str::to_owned);
    test.says([
        UiUpdate::ProjectFiles("a".to_owned(), files.into()),
        UiUpdate::Changes(
            "a".to_owned(),
            vec![FileDiff {
                file,
                diff: "@@ -0,0 +1 @@\n+one\n".to_owned(),
                changed_outside: false,
            }],
        ),
    ]);
    let said = test.window.accessibility_json().to_string();
    assert!(
        said.contains("retry.rs") && said.contains("New"),
        "the folder with the change is open"
    );
    assert!(!said.contains("a.md"), "the other one is not");
    test.window.click("tree-docs");
    test.frames();
    assert!(test.window.accessibility_json().to_string().contains("a.md"));

    test.window.click("tree-src/retry.rs");
    test.frames();
    assert_eq!(test.window.state.view, View::Changes);
    assert_eq!(test.window.state.file.as_deref(), Some("src/retry.rs"));
}

#[test]
fn a_card_is_added_and_removed() {
    let mut test = opened();
    test.window.click("session-a");
    let has = |test: &Test, card: &str| test.window.accessibility_json().to_string().contains(card);
    test.window.click("add-widget");
    test.frames();
    test.window.click("add-Note");
    test.window.click("remove-Context");
    test.window.click("close-sheet");
    test.frames();
    assert!(has(&test, "\"Note\"") && !has(&test, "\"Context\""));
    test.window.click("more-note");
    test.frames();
    test.window.click("card-remove");
    test.frames();
    assert!(!test.window.state.board.has(Widget::Note));
}

#[test]
fn the_commits_of_the_branch_stand_on_a_card() {
    let mut test = opened();
    test.window.click("session-a");
    let asks = UiAction::Session("a".to_owned(), SessionAction::ListCommits);
    assert!(test.asked().contains(&asks));
    let commit = Commit {
        subject: "Keep the order".to_owned(),
        when: "14:13".to_owned(),
    };
    test.says([UiUpdate::Commits(
        "a".to_owned(),
        Commits {
            per_day: vec![0, 2],
            last: vec![commit],
        },
    )]);
    test.frames();
    let said = test.window.accessibility_json().to_string();
    assert!(said.contains("Keep the order") && said.contains("2 today"), "{said}");
    let doing = Doing {
        id: "a".to_owned(),
        asks: false,
        at_work: true,
    };
    test.says([UiUpdate::Doing(vec![doing])]);
    assert!(!test.asked().contains(&asks));
    test.says([UiUpdate::Doing(Vec::new())]);
    assert!(test.asked().contains(&asks), "the turn may have ended with a commit");
}

#[test]
fn a_card_says_what_the_work_costs() {
    let mut test = opened();
    test.window.click("session-a");
    let asks = UiAction::Session("a".to_owned(), SessionAction::ReadSpend);
    assert!(test.asked().contains(&asks));
    let cost = |micro_usd, partly| Cost { micro_usd, partly };
    let mut says = |session, days: Vec<Cost>| {
        test.says([UiUpdate::Spend("a".to_owned(), Spend { session, days })]);
        test.window.accessibility_json().to_string()
    };
    let known = says(cost(420_000, false), vec![cost(0, false), cost(960_000, true)]);
    assert!(known.contains("$0.42") && known.contains("$0.96+ today"), "{known}");
    let unknown = says(cost(0, true), vec![cost(0, false), cost(0, true)]);
    assert!(unknown.contains("The price of this model is not known."), "{unknown}");
}
