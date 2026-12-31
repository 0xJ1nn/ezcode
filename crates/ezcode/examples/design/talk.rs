//! The conversation of the sample session.

use ezcode::session::{Block, Changed, Kind, Outcome, Part, Point, Role, Run, Step};

use crate::NOW;

fn step(role: Role, what: &str, more: &str, took: &str, outcome: Outcome) -> Step {
    let [what, more, took] = [what, more, took].map(str::to_owned);
    Step {
        kind: Kind::Crew(role),
        call: String::new(),
        what,
        more,
        took,
        outcome,
    }
}

fn plain(words: &str) -> Run {
    Run::Plain(words.to_owned())
}

fn strong(words: &str) -> Run {
    Run::Strong(words.to_owned())
}

fn steps() -> Part {
    let steps = vec![
        step(
            Role::Scout,
            "Read the project",
            "6 files, and every place that retries",
            "48 s",
            Outcome::Plain,
        ),
        step(
            Role::Builder,
            "Added the webhook receiver",
            "4 files, one database change you allowed",
            "8 min",
            Outcome::Lines(215, 7),
        ),
        step(
            Role::Tester,
            "Ran the webhook tests",
            "12 of 14 passed",
            "2 min",
            Outcome::Failed {
                what: "2 failed".to_owned(),
                why: String::new(),
            },
        ),
        step(
            Role::Builder,
            "Fixed the retry delay",
            "It started at zero, now at one second",
            "2 min",
            Outcome::Lines(31, 17),
        ),
        step(
            Role::Tester,
            "Running all tests",
            "42 of 62 passed",
            "",
            Outcome::Running(Some(NOW - 148)),
        ),
    ];
    Part::Steps {
        took: None,
        since: Some(NOW - 18 * 60),
        steps,
        open: true,
    }
}

fn files() -> Part {
    let files = [
        ("src/retry.rs", 31, 17),
        ("tests/webhooks.rs", 74, 0),
        ("src/routes.rs", 9, 1),
        ("src/webhooks.rs", 118, 6),
        ("migrations/0012_webhook_events.sql", 14, 0),
    ];
    Part::Files(
        files
            .map(|(path, added, removed)| Changed {
                path: path.to_owned(),
                added,
                removed,
                is_new: removed == 0,
            })
            .into(),
    )
}

/// All of it.
pub fn talk() -> Vec<Part> {
    let first = vec![
        plain("Stripe sends an event again when it gets no answer in time. I will "),
        strong("store each event id first"),
        plain(", so a repeat is skipped, and then do the slow work from a queue."),
    ];
    let point = |words| Point {
        words,
        ..Point::default()
    };
    let points = vec![
        point(vec![
            strong("Repeats are safe."),
            plain(" The same event is stored once, in "),
            Run::Code("webhook_events".to_owned()),
            plain("."),
        ]),
        point(vec![
            strong("Answers are fast."),
            plain(" The receiver replies first and works later."),
        ]),
        point(vec![
            strong("Retries wait."),
            plain(" One second, then two, then four."),
        ]),
    ];
    let last = "Webhooks work end to end. Three things to know while the last tests run:";
    vec![
        Part::You {
            words: "Add billing webhooks and make retries safe.".to_owned(),
            note: None,
            id: String::new(),
        },
        Part::Answer(vec![Block::Text(first)]),
        steps(),
        Part::Answer(vec![Block::Text(vec![plain(last)]), Block::List(points)]),
        files(),
    ]
}
