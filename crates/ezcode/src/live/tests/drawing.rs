//! How often the window is drawn, and how much of it.

use ez_protocol::{Event, UiUpdate};

use super::{Test, opened};

fn says(id: &str, text: String) -> UiUpdate {
    UiUpdate::Event(Event::MessageDelta {
        session_id: id.to_owned(),
        message_id: "m".to_owned(),
        text,
    })
}

/// How often the window was drawn while each of these pieces came in a frame of its own.
fn draws(test: &mut Test, pieces: impl IntoIterator<Item = UiUpdate>) -> u64 {
    let before = test.window.stats.rebuilds;
    for piece in pieces {
        test.server.news.borrow_mut().push_back(piece);
        test.window.frame(1.0 / 60.0);
    }
    test.window.stats.rebuilds - before
}

#[test]
fn what_another_session_writes_draws_nothing() {
    let mut test = opened();
    test.window.click("session-a");
    test.frames();
    let words = |id: &'static str| (0..30).map(move |at| says(id, format!("word {at} ")));
    // The time beside a session can change meanwhile.
    assert!(draws(&mut test, words("b")) <= 1);
    assert!(draws(&mut test, words("a")) >= 30);
}

#[test]
fn of_a_long_answer_only_what_is_in_view_is_built() {
    let mut test = opened();
    test.window.click("session-a");
    test.frames();
    let all: String = (0..400).map(|at| format!("Paragraph {at}.\n\n")).collect();
    test.says([says("a", all)]);
    test.frames();
    let built = test.window.elements();
    let shows = |words: &str| built.iter().any(|one| one.text.as_deref() == Some(words));
    assert!(shows("Paragraph 399."), "it is at its end");
    assert!(!shows("Paragraph 0."));
    let count = built
        .iter()
        .filter(|one| one.text.as_deref().is_some_and(|words| words.starts_with("Paragraph")))
        .count();
    assert!(count < 120, "{count} paragraphs are built");
}
