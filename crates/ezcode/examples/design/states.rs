//! States that the main sample does not show.

use ez_protocol::{ErrorCause, Event, KeyCheck};
use ezcode::session::{Again, Kind, Outcome, Part, Sign, Step, Trouble};
use ezcode::{Form, Known, NoModels, Over, Said, Tale, Window};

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
    tale.talk.to_vec()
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
            wants_key: cause == ErrorCause::Key,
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

/// The wait before a busy provider is asked again.
pub fn again(window: &mut Window) {
    window.tale.again = Some(Again {
        provider: Some("OpenRouter".to_owned()),
        answered: true,
        wait: 8,
        until: window.seconds + 6,
    });
}

fn known(name: &str, about: &str, models: usize, connected: bool) -> Known {
    let id = name.to_lowercase();
    Known {
        address: Some(format!("https://api.{id}.com/v1")),
        page: Some(format!("https://docs.{id}.com")),
        id,
        name: name.to_owned(),
        about: about.to_owned(),
        models,
        connected,
    }
}

/// The list of providers.
pub fn providers(window: &mut Window) {
    window.connect.providers = vec![
        known("Ollama", "Runs on this Mac, no key needed", 3, true),
        known("Anthropic", "Claude", 16, false),
        known("OpenAI", "GPT", 29, false),
        known("Google", "Gemini", 30, false),
        known("OpenRouter", "Every maker, one key", 367, false),
    ];
    window.over = Some(Over::Providers);
}

/// The form of a provider with a key typed, and what is known about it.
pub fn key(window: &mut Window, said: Said) {
    let mut form = Form::new(Some(known("Anthropic", "Claude", 16, false)));
    if said != Said::Nothing {
        form.key.replace_str("sample-key-for-the-board");
    }
    form.learn(said);
    window.connect.form = Some(form);
    window.over = Some(Over::Providers);
}

/// The form for another server.
pub fn server(window: &mut Window) {
    let mut form = Form::new(None);
    form.name.insert("Office");
    if let Some(address) = &mut form.address {
        address.insert("http://10.0.0.12:8000/v1");
    }
    window.connect.form = Some(form);
    window.over = Some(Over::Providers);
}

/// The model menu while there is nothing to choose.
pub fn no_models(window: &mut Window, why: NoModels) {
    window.offers.clear();
    window.connect.none = why;
    window.menu = Some(ezcode::Menu::Model);
}

/// An answer to the form of a key.
pub fn heard(window: &mut Window, said: KeyCheck) {
    key(window, Said::Heard(said));
}
