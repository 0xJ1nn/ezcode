//! Parts of a conversation that the main sample does not show.

use ez_protocol::{ErrorCause, Event};
use ezcode::Tale;
use ezcode::session::{Kind, Outcome, Part, Sign, Step, Trouble};

/// An answer with code and a table, read from its Markdown as a session sends it.
pub fn answers() -> Vec<Part> {
    let text = r#"The receiver stores the id first and answers before the slow work starts:

```src/webhooks.rs
pub async fn receive(State(db): State<Db>, body: Bytes) -> Result<StatusCode> {
    let event = Event::verified(&body, &db.secret)?;
    // Stripe repeats an event when it gets no answer in time.
    if !db.remember(&event.id).await? {
        return Ok(StatusCode::OK);
    }
    db.queue(event).await?;
    Ok(StatusCode::ACCEPTED)
}
```

Run it with one command:

```sh
cargo test webhooks -- --nocapture
```

I ran the page three times with each version:

| Version | Queries | First load | Notes |
|---|---|---|---|
| `main` | 212 | 2.1 s | One query for each order |
| **One query** | 1 | 340 ms | Orders and their items together |
| **With the index** | 1 | 90 ms | The index covers the sort |
"#;
    let mut tale = Tale::default();
    let answer = Event::MessageDelta {
        session_id: "hooks".to_owned(),
        message_id: String::new(),
        text: text.to_owned(),
    };
    tale.apply(answer, None);
    tale.read_answer();
    tale.talk
}

/// Lines about the session itself, and steps that did not work.
pub fn notes() -> Vec<Part> {
    let note = |sign, words: &str| Part::Note(Some(sign), words.to_owned());
    let failed = |kind, what: &str, more: &str, why: &str| Step {
        kind,
        call: String::new(),
        what: what.to_owned(),
        more: more.to_owned(),
        took: String::new(),
        outcome: Outcome::Failed {
            what: "Failed".to_owned(),
            why: why.to_owned(),
        },
    };
    let did = |kind, what: &str, more: &str, outcome| Step {
        kind,
        call: String::new(),
        what: what.to_owned(),
        more: more.to_owned(),
        took: "1 s".to_owned(),
        outcome,
    };
    let steps = vec![
        did(Kind::Read, "Read", "src/cart.rs", Outcome::Plain),
        failed(
            Kind::Change,
            "Edit",
            "vendor/tokio/time.rs",
            "Your hook said: files in vendor/ are not changed by hand.",
        ),
        failed(
            Kind::Command,
            "Run",
            "cargo test cart",
            "1 of 48 tests failed: cart::total_after_midnight",
        ),
        did(Kind::Change, "Edit", "src/cart.rs", Outcome::Lines(4, 1)),
        did(Kind::Command, "Run", "cargo test cart", Outcome::Running(None)),
    ];
    vec![
        note(Sign::Model, "Goes on with GLM-5.4"),
        Part::You {
            words: "Use a queue for the slow part.".to_owned(),
            note: None,
            id: String::new(),
        },
        note(Sign::Back, "Went back to here"),
        note(Sign::Summary, "What came before was summarized to make room"),
        note(Sign::Stop, "Stopped"),
        Part::Steps {
            took: Some("3 min".to_owned()),
            since: None,
            steps,
            open: true,
        },
    ]
}

/// A provider that did not answer, and one that refused the key.
pub fn errors() -> Vec<Part> {
    let trouble = |provider: &str, cause, words: &str| {
        Part::Trouble(Trouble {
            words: words.to_owned(),
            cause,
            provider: Some(provider.to_owned()),
            again: cause == ErrorCause::NoAnswer,
        })
    };
    vec![
        trouble(
            "OpenRouter",
            ErrorCause::NoAnswer,
            "It was busy three times in a row (503). Your message and the changes so far are kept.",
        ),
        trouble(
            "Anthropic",
            ErrorCause::Key,
            "It answered 401. The key may have been deleted or replaced.",
        ),
    ]
}
