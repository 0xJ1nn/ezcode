//! Where every row of a conversation stands, frame by frame.

use std::collections::BTreeMap;

use ez_protocol::{
    ChangedFile, Commits, Event, FileKind, MemberState, SessionAction, Spend, Standing, ToolResult, UiAction, UiUpdate,
};
use serde_json::json;

use super::{Test, opened};
use crate::session::Part;
use crate::tale::QUEUED;

/// The words in the conversation and the top of each, as one frame shows them.
pub(super) type Frame = BTreeMap<String, f32>;

const HALF: f32 = 0.5;

impl Test {
    pub(super) fn frame(&mut self) -> Frame {
        self.window.frame(1.0 / 60.0);
        let all = self.window.elements();
        let shown = all
            .iter()
            .filter(|one| one.path.contains("/talk/") && one.visible[3] > 0.0);
        let mut frame = Frame::new();
        let mut twice = Vec::new();
        for one in shown {
            let Some(words) = one.text.clone().filter(|words| !words.is_empty()) else {
                continue;
            };
            if frame.insert(words.clone(), one.rect[1]).is_some() {
                twice.push(words);
            }
        }
        // Of words that stand there twice it cannot be said which of them moved.
        frame.retain(|words, _| !twice.contains(words));
        frame
    }

    /// The next frames, until nothing should move any more.
    fn film(&mut self) -> Vec<Frame> {
        (0..90).map(|_| self.frame()).collect()
    }

    /// Shows another session, with the motion that a click of yours has and one of a test does not.
    fn turns_to(&mut self, session: &str) -> Vec<Frame> {
        self.window.update(|window, tx| {
            tx.animated();
            window.show(session, tx);
        });
        self.film()
    }

    /// What the server says, and the frames after it.
    pub(super) fn films(&mut self, news: impl IntoIterator<Item = UiUpdate>) -> Vec<Frame> {
        self.server.news.borrow_mut().extend(news);
        self.film()
    }
}

/// The words that stood in more than one place in these frames, and the places.
fn moved(film: &[Frame]) -> BTreeMap<&str, Vec<f32>> {
    let mut places: BTreeMap<&str, Vec<f32>> = BTreeMap::new();
    for (words, top) in film.iter().flatten() {
        let seen = places.entry(words).or_default();
        if seen.last().is_none_or(|last| (last - top).abs() > HALF) {
            seen.push(*top);
        }
    }
    places.retain(|_, seen| seen.len() > 1);
    places
}

/// A session of many turns, in which every line says where it is from.
fn story(id: &str, lines: usize) -> Vec<Event> {
    (0..12).flat_map(|turn| a_turn(id, turn, lines)).collect()
}

fn a_turn(id: &str, turn: usize, lines: usize) -> Vec<Event> {
    let session_id = || id.to_owned();
    let call_id = format!("call-{turn}");
    let answer: Vec<String> = (0..lines).map(|line| format!("{id} {turn} answer {line}")).collect();
    vec![
        said(id, &format!("{id} {turn} question")),
        Event::ToolCall {
            session_id: session_id(),
            call_id: call_id.clone(),
            name: "read".to_owned(),
            input: json!({ "path": format!("{id}-{turn}.rs") }),
        },
        Event::ToolResultEvent {
            session_id: session_id(),
            call_id,
            result: ToolResult::Ok { output: json!("done") },
        },
        answers(id, &answer.join("\n\n")),
        rests(id),
    ]
}

pub(super) fn said(id: &str, words: &str) -> Event {
    Event::MessageUser {
        session_id: id.to_owned(),
        message_id: words.to_owned(),
        text: words.to_owned(),
        images: Vec::new(),
    }
}

pub(super) fn answers(id: &str, text: &str) -> Event {
    Event::MessageDelta {
        session_id: id.to_owned(),
        message_id: "answer".to_owned(),
        text: text.to_owned(),
    }
}

fn rests(id: &str) -> Event {
    Event::Status {
        session_id: id.to_owned(),
        member: "ez".to_owned(),
        state: MemberState::Idle,
    }
}

pub(super) fn replay(id: &str, events: Vec<Event>) -> UiUpdate {
    UiUpdate::Replay {
        session_id: id.to_owned(),
        events,
        standing: Standing::default(),
    }
}

/// A window with two open sessions whose rows have other heights, showing the first.
fn two() -> Test {
    let mut test = opened();
    test.window.set_system_reduced_motion(false);
    test.window.click("session-b");
    test.films([replay("b", story("b", 9))]);
    test.window.click("session-a");
    test.films([replay("a", story("a", 1))]);
    test
}

#[test]
fn a_session_that_is_switched_to_stands_at_its_end_at_once() {
    let mut test = two();
    for (session, last) in [("b", "b 11 answer 8"), ("a", "a 11 answer 0"), ("b", "b 11 answer 8")] {
        let film = test.turns_to(session);
        assert!(film[0].contains_key(last), "{session} opens elsewhere: {:?}", film[0]);
        assert_eq!(moved(&film), BTreeMap::new(), "{session}");
    }
}

#[test]
fn a_session_you_read_from_above_opens_at_its_end_too() {
    let mut test = two();
    test.window.update(|_, tx| tx.scroll_to_instant("flow-a", 0.0, 0.0));
    let top = test.film().pop().unwrap_or_default();
    assert!(top.contains_key("a 0 question"), "{top:?}");
    let film = test.turns_to("b");
    assert!(
        film[0].contains_key("b 11 answer 8"),
        "it opens elsewhere: {:?}",
        film[0]
    );
    assert_eq!(moved(&film), BTreeMap::new());
}

#[test]
fn a_session_opened_for_the_first_time_stands_still() {
    let mut test = opened();
    test.window.click("session-a");
    let film = test.films([replay("a", story("a", 9))]);
    assert!(
        film[0].contains_key("a 11 answer 8"),
        "it opens elsewhere: {:?}",
        film[0]
    );
    assert_eq!(moved(&film), BTreeMap::new());
}

#[test]
fn nothing_moves_when_the_server_is_there_again() {
    let mut test = two();
    let closed = |test: &Test| {
        let parts = test.window.state.tale.talk.iter();
        parts
            .filter(|part| matches!(part, Part::Steps { open: false, .. }))
            .count()
    };
    let at = test.window.state.tale.talk.len() - 2;
    test.window.update(|window, _| window.open_or_close(at));
    let before = test.film().pop().unwrap_or_default();
    assert_eq!(closed(&test), 1);
    let mut film = vec![before];
    film.extend(test.films([replay("a", story("a", 1))]));
    assert_eq!(moved(&film), BTreeMap::new());
    assert_eq!(closed(&test), 1, "the steps you closed are open");
}

#[test]
fn a_waiting_message_that_is_read_leaves_the_rest_where_it_is() {
    let mut test = two();
    test.films([UiUpdate::Event(answers("a", "Looking at it."))]);
    test.window.update(|window, _| {
        window.tale.send("And the docs".to_owned(), QUEUED);
    });
    let name = |test: &Test| {
        let talk = &test.window.state.tale.talk;
        talk.name(talk.len() - 1)
    };
    let (before, waiting) = (test.film().pop().unwrap_or_default(), name(&test));
    let mut film = vec![before];
    film.extend(test.films([UiUpdate::Event(said("a", "And the docs"))]));
    assert_eq!(name(&test), waiting, "it became another row");
    // The line under it goes, so what is above comes down by its height, once.
    let far: Vec<_> = moved(&film)
        .into_iter()
        .filter(|(_, places)| places.len() > 2)
        .collect();
    assert!(far.is_empty(), "{far:?}");
}

#[test]
fn what_you_read_stays_when_something_above_it_goes() {
    let mut test = opened();
    test.window.set_system_reduced_motion(false);
    test.window.click("session-a");
    let mut events = story("a", 2);
    events.insert(10, files("a", &["one.rs", "two.rs", "three.rs"]));
    test.films([replay("a", events)]);
    test.window.update(|_, tx| tx.scroll_to_instant("flow-a", 0.0, 900.0));
    let before = test.film().pop().unwrap_or_default();
    assert!(before.keys().any(|words| words.ends_with("question")), "{before:?}");
    let mut film = vec![before];
    film.extend(test.films([UiUpdate::Event(files("a", &["one.rs", "two.rs", "three.rs"]))]));
    assert_eq!(moved(&film), BTreeMap::new());
}

fn files(id: &str, paths: &[&str]) -> Event {
    let file = |path: &&str| ChangedFile {
        path: (*path).to_owned(),
        kind: FileKind::Modified,
        added: 3,
        removed: 1,
    };
    Event::FilesChanged {
        session_id: id.to_owned(),
        files: paths.iter().map(file).collect(),
    }
}

#[test]
fn the_panel_keeps_what_it_shows_until_the_server_says_it_again() {
    let mut test = two();
    test.films([
        UiUpdate::Commits("a".to_owned(), Commits::default()),
        UiUpdate::Spend("a".to_owned(), Spend::default()),
    ]);
    test.asked();
    test.films([replay("a", story("a", 1))]);
    let tale = &test.window.state.tale;
    assert!(tale.commits.is_some() && tale.spend.is_some());
    let ask = |what| UiAction::Session("a".to_owned(), what);
    let wants = [ask(SessionAction::ListCommits), ask(SessionAction::ReadSpend)];
    assert_eq!(test.asked(), wants);
}
