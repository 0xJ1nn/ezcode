use ez_protocol::{CodeError, Event, MemberState, ModelId, PendingApproval, Question, Standing, ToolResult};
use serde_json::json;

use super::{QUEUED, Tale};
use crate::session::{Block, Outcome, Part, Run, Sign};

fn s() -> String {
    "s-1".to_owned()
}

fn user(text: &str) -> Event {
    Event::MessageUser {
        session_id: s(),
        message_id: format!("m-{text}"),
        text: text.to_owned(),
        images: Vec::new(),
    }
}

fn delta(text: &str) -> Event {
    Event::MessageDelta {
        session_id: s(),
        message_id: "m-9".to_owned(),
        text: text.to_owned(),
    }
}

fn call(id: &str, name: &str, input: serde_json::Value) -> Event {
    Event::ToolCall {
        session_id: s(),
        call_id: id.to_owned(),
        name: name.to_owned(),
        input,
    }
}

fn result(id: &str, result: ToolResult) -> Event {
    Event::ToolResultEvent {
        session_id: s(),
        call_id: id.to_owned(),
        result,
    }
}

fn idle() -> Event {
    Event::Status {
        session_id: s(),
        member: "ez".to_owned(),
        state: MemberState::Idle,
    }
}

fn a_turn() -> Vec<Event> {
    let ok = ToolResult::Ok { output: json!("done") };
    let bad = ToolResult::Error {
        message: "no".to_owned(),
    };
    vec![
        user("Fix it"),
        delta("I will **look"),
        delta("** first."),
        call("c-1", "read", json!({"path": "a.rs"})),
        result("c-1", ok),
        call("c-2", "shell", json!({"command": "cargo test"})),
        result("c-2", bad),
        delta("Done."),
        idle(),
    ]
}

#[test]
fn a_turn_becomes_a_message_an_answer_its_steps_and_the_end() -> Result<(), String> {
    let mut tale = Tale::default();
    for (at, event) in a_turn().into_iter().enumerate() {
        tale.apply(event, Some(at as i64 * 10));
        tale.read_answer();
    }
    let [
        Part::You { words, note: None, .. },
        Part::Answer(first),
        Part::Steps {
            took: Some(took),
            steps,
            ..
        },
        Part::Answer(_),
    ] = &tale.talk[..]
    else {
        return Err(format!("{:?}", tale.talk));
    };
    assert_eq!(words, "Fix it");
    let Block::Text(runs) = &first[0] else {
        return Err(format!("{first:?}"));
    };
    assert_eq!(runs[1], Run::Strong("look".to_owned()));
    assert_eq!(took, "40 s");
    assert_eq!((steps[0].more.as_str(), steps[0].took.as_str()), ("a.rs", "10 s"));
    let failed = Outcome::Failed {
        what: "Failed".to_owned(),
        why: "no".to_owned(),
    };
    assert_eq!(steps[1].outcome, failed);
    assert!(tale.since.is_none());
    Ok(())
}

#[test]
fn a_saved_session_opens_without_times_it_does_not_know() -> Result<(), String> {
    let mut events = a_turn();
    events.truncate(6);
    let standing = Standing {
        turn_ms: Some(5_000),
        queue: vec!["And then?".to_owned()],
        ..Standing::default()
    };
    let mut tale = Tale::default();
    tale.replay(events, standing, 100);
    assert_eq!(tale.since, Some(95));
    assert!(matches!(tale.talk.last(), Some(Part::You { note: Some(_), .. })));
    let Some(Part::Steps { steps, took: None, .. }) = tale.talk.get(2) else {
        return Err(format!("{:?}", tale.talk));
    };
    assert_eq!(steps[0].took, "");
    assert_eq!(steps[1].outcome, Outcome::Running(None));
    Ok(())
}

#[test]
fn a_message_sent_while_it_works_moves_to_where_it_is_read() {
    let mut tale = Tale::default();
    tale.apply(user("One"), Some(0));
    tale.send("Two".to_owned(), QUEUED);
    tale.apply(call("c-1", "read", json!({"path": "a.rs"})), Some(1));
    tale.apply(user("Two"), Some(2));
    assert!(matches!(
        &tale.talk[..],
        [
            Part::You { .. },
            Part::Steps { took: Some(_), .. },
            Part::You { note: None, .. }
        ]
    ));
    tale.send("Three".to_owned(), QUEUED);
    tale.give_back("Three");
    assert_eq!(tale.talk.len(), 3);
}

#[test]
fn a_question_reads_as_one() {
    let mut tale = Tale::default();
    tale.asks(PendingApproval {
        number: 4,
        question: Question {
            verb: "run".to_owned(),
            target: "cargo update".to_owned(),
            detail: vec!["It needs the network.".to_owned()],
            untrusted: false,
        },
        open: false,
    });
    let ask = tale.ask.as_ref().map(|ask| (ask.number, ask.title.as_str()));
    assert_eq!(ask, Some((4, "Run cargo update?")));
    tale.apply(idle(), Some(1));
    assert!(tale.ask.is_none());
}

#[test]
fn errors_in_the_code_are_a_line_with_the_first_of_them() {
    let error = |line| CodeError {
        path: "src/cart.rs".to_owned(),
        line,
        column: 5,
        message: "mismatched types\nexpected u32".to_owned(),
    };
    let told = |errors: Vec<CodeError>, more| {
        let mut tale = Tale::default();
        let (session_id, call_id) = (s(), "c-1".to_owned());
        tale.apply(
            Event::CodeErrors {
                session_id,
                call_id,
                errors,
                more,
            },
            None,
        );
        tale.talk.to_vec()
    };
    let one = "1 error in the code · src/cart.rs:7 mismatched types".to_owned();
    assert_eq!(told(vec![error(7)], 0), [Part::Note(None, one)]);
    let many = "5 errors in the code · src/cart.rs:7 mismatched types".to_owned();
    assert_eq!(told(vec![error(7), error(9)], 3), [Part::Note(None, many)]);
    assert!(told(Vec::new(), 0).is_empty());
}

#[test]
fn a_model_that_steps_in_is_named_and_the_session_keeps_its_own() {
    let model = |id: &str| ModelId {
        provider: "zai".to_owned(),
        id: id.to_owned(),
    };
    let mut tale = Tale {
        model: Some(model("glm-5.4")),
        ..Tale::default()
    };
    let steps_in = Event::ModelSteppedIn {
        session_id: s(),
        model: model("glm-5.4-air"),
        instead_of: model("glm-5.4"),
        reason: "Z.ai did not answer".to_owned(),
    };
    tale.apply(steps_in, None);
    let line = "Z.ai did not answer · zai/glm-5.4-air steps in".to_owned();
    assert_eq!(tale.talk[..], [Part::Note(Some(Sign::Model), line)]);
    assert_eq!(tale.model, Some(model("glm-5.4")));
}

#[test]
fn a_wait_for_the_provider_stands_until_something_comes() {
    let mut tale = Tale::default();
    let waits = || Event::SessionRetrying {
        session_id: "s-1".to_owned(),
        message: "acme is rate limiting requests (HTTP 429)".to_owned(),
        attempt: 1,
        wait_ms: 7500,
    };
    tale.apply(waits(), Some(100));
    let wait = tale.again.take();
    assert_eq!(
        wait.map(|wait| (wait.answered, wait.wait, wait.until)),
        Some((true, 8, 108))
    );

    tale.apply(waits(), Some(100));
    let words = Event::MessageDelta {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: "Here".to_owned(),
    };
    tale.apply(words, Some(109));
    assert_eq!(tale.again, None);

    tale.apply(waits(), None);
    assert_eq!(tale.again, None, "a saved session waits for nothing");
}
