//! What you see while you scroll through a long conversation.

use ez_protocol::UiUpdate;

use super::steady::{Frame, answers, replay, said};
use super::{Test, opened};

/// A turn whose answer has every kind of block, some of them much higher than others.
fn a_turn(turn: usize) -> String {
    let long =
        |name: &str| format!("{turn} {name}") + &" and it goes on for quite a few words more".repeat(turn % 5 * 4);
    let code: String = (0..turn % 4 * 9 + 1)
        .map(|line| format!("let line_{turn}_{line} = {line};\n"))
        .collect();
    format!(
        "## {turn} heading\n\n{}\n\n```rust\n{code}```\n\n- {}\n- {turn} short\n\n| {turn} head | b |\n|---|---|\n\
         | {turn} cell | {} |\n\n> {turn} said\n\n{turn} end",
        long("first"),
        long("point"),
        long("wide"),
    )
}

/// How far the words that both frames show went, the least and the most.
fn went(before: &Frame, after: &Frame) -> Option<(f32, f32)> {
    let steps = after
        .iter()
        .filter_map(|(words, top)| before.get(words).map(|was| top - was));
    steps.fold(None, |went, step| {
        let (low, high) = went.unwrap_or((step, step));
        Some((step.min(low), step.max(high)))
    })
}

/// A window at the end of a session of forty such turns.
fn long() -> Test {
    let mut test = opened();
    test.window.click("session-a");
    let story = (0..40).flat_map(|turn| [said("a", &format!("{turn} question")), answers("a", &a_turn(turn))]);
    test.films([replay("a", story.collect())]);
    test
}

impl Test {
    /// Turns the wheel by `by` in each of `frames` frames, and says which of them did not go just as far.
    fn wheels(&mut self, by: f32, frames: usize) -> Vec<(usize, Option<(f32, f32)>)> {
        let mut before = self.frame();
        let mut faults = Vec::new();
        for at in 0..frames {
            self.window.wheel(600.0, 400.0, by);
            let after = self.frame();
            let went = went(&before, &after);
            if !went.is_some_and(|(low, high)| (low - by).abs() < 1.0 && (high - by).abs() < 1.0) {
                faults.push((at, went));
            }
            before = after;
        }
        faults
    }
}

#[test]
fn a_long_conversation_scrolls_without_a_jump() {
    let mut test = long();
    assert_eq!(test.wheels(30.0, 400), [], "on the way up");
    assert_eq!(test.wheels(-30.0, 300), [], "on the way down");
}

#[test]
fn what_you_read_stands_still_while_the_answer_grows_below_it() {
    let mut test = long();
    test.wheels(30.0, 100);
    let mut before = test.frame();
    for piece in a_turn(23).split_inclusive(' ') {
        let news = UiUpdate::Event(answers("a", piece));
        test.server.news.borrow_mut().push_back(news);
        let after = test.frame();
        assert_eq!(went(&before, &after), Some((0.0, 0.0)), "after {piece:?}");
        before = after;
    }
}
