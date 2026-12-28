//! The window with the sample session of the design, to compare the two and to try the window without a server.
//!
//!   cargo run -p ezcode --example design
//!   cargo run -p ezcode --example design -- --scene silver --size 1440x900 --scale 2 --snap window.png
#![forbid(unsafe_code)]

mod states;

use std::path::PathBuf;

use ez_client::reading::{TodoItem, TodoStatus};
use ez_protocol::{ChangedFile, Effort, FileDiff, FileKind, ModelId, PermissionMode};
use ezcode::session::{Ask, Block, Changed, Choices, Kind, Outcome, Part, Point, Role, Row, Run, Standing, Step};
use ezcode::{Behind, Diff, Facts, Menu, Offer, Over, Scene, Size, Style, Tale, Texture, Theme, View, Widget, Window};

fn row(id: &str, title: &str, project: &str, ago: &str, standing: Standing) -> Row {
    let [id, title, project, ago] = [id, title, project, ago].map(str::to_owned);
    Row {
        id,
        title,
        project,
        waits: (standing == Standing::NeedsYou).then(|| "Wants to update a package".to_owned()),
        ago,
        standing,
    }
}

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

fn sessions() -> Vec<Row> {
    vec![
        row("hooks", "Add billing webhooks", "checkout", "18m", Standing::Working),
        row("cart", "Fix the flaky cart test", "checkout", "6m", Standing::NeedsYou),
        row("toml", "Move settings to one file", "atlas", "9m", Standing::Working),
        row("orders", "Speed up the orders page", "checkout", "31m", Standing::Ready),
        row("install", "Rewrite the install page", "site", "1h", Standing::Ready),
        row("cache", "How the tile cache works", "atlas", "3h", Standing::Done),
    ]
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
            })
            .into(),
    )
}

fn talk() -> Vec<Part> {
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

/// What changed in the file of the sample that can be read.
fn webhooks() -> Diff {
    const LINES: &str = r#"@@ -38,6 +38,18 @@
 pub async fn receive(State(db): State<Db>, body: Bytes) -> Result<StatusCode> {
     let event = Event::verified(&body, &db.secret)?;
-    handle(&db, event).await?;
+    // Stripe repeats an event when it gets no answer in time.
+    if !db.remember(&event.id).await? {
+        return Ok(StatusCode::OK);
+    }
+    db.queue(event).await?;
     Ok(StatusCode::ACCEPTED)
 }
 
+impl Db {
+    /// True the first time an event is seen.
+    pub async fn remember(&self, id: &str) -> Result<bool> {
+        let done = sqlx::query!("insert into webhook_events (id) values ($1) on conflict do nothing", id)
+            .execute(&self.pool).await?;
+        Ok(done.rows_affected() == 1)
+    }
+}
"#;
    let file = ChangedFile {
        path: "src/webhooks.rs".to_owned(),
        kind: FileKind::Modified,
        added: 118,
        removed: 6,
    };
    Diff::from(FileDiff {
        file,
        diff: LINES.to_owned(),
        changed_outside: false,
    })
}

/// What is to be done in the sample, and how much its model holds.
fn facts() -> Facts {
    let item = |(text, status): (&str, TodoStatus)| TodoItem {
        text: text.to_owned(),
        status,
    };
    let todo = [
        ("Store each event before answering", TodoStatus::Done),
        ("Skip events seen before", TodoStatus::Done),
        ("Retry with a growing delay", TodoStatus::Done),
        ("Pass the whole test suite", TodoStatus::InProgress),
        ("Write the docs page", TodoStatus::Pending),
    ];
    let mut facts = Facts::default();
    facts.todo = todo.map(item).into();
    facts.held = 76_000;
    facts
}

/// The models of the design, and the highest level of each.
fn offers() -> Vec<Offer> {
    let all = [
        ("GLM-5.4", "Z.ai", Effort::Max),
        ("Claude Opus 5.6", "Anthropic", Effort::Max),
        ("GPT-5.6", "OpenAI", Effort::Max),
        ("DeepSeek V4 Pro", "DeepSeek", Effort::Max),
        ("Kimi K3.1 Pro", "Moonshot AI", Effort::Max),
        ("Gemini 3.8 Flash", "Google", Effort::High),
    ];
    let offer = |(name, provider, most): (&str, &str, Effort)| Offer {
        model: ModelId {
            provider: provider.to_owned(),
            id: name.to_owned(),
        },
        name: name.to_owned(),
        provider: provider.to_owned(),
        most: Some(most),
        chosen: name == "GLM-5.4",
    };
    all.map(offer).into()
}

fn sample() -> Window {
    let choices = Choices {
        mode: PermissionMode::Build,
        crew: Some("Build & Check".to_owned()),
        model: "GLM-5.4".to_owned(),
        provider: "Z.ai".to_owned(),
        effort: Effort::Max,
        levels: vec![Effort::Low, Effort::High, Effort::Max],
    };
    let style = Style {
        behind: Behind::Light(Texture::Pixels),
        ..Style::default()
    };
    let mut window = Window::new(style, Texture::Pixels, choices);
    window.name = "Alex Morgan".to_owned();
    window.sessions = sessions();
    window.shown = Some("hooks".to_owned());
    window.tale.talk = talk();
    window.tale.since = Some(NOW - 1106);
    window.tale.facts = facts();
    window.room = Some(200_000);
    window.tale.branch = Some("feat/webhooks".to_owned());
    window.tale.diffs = vec![webhooks()];
    window.seconds = NOW;
    window.whole = true;
    window.projects = ["checkout", "atlas", "site"].map(PathBuf::from).into();
    window.project = Some(PathBuf::from("checkout"));
    window.offers = offers();
    window
}

fn behind(window: &mut Window, texture: Texture) {
    window.style.behind = Behind::Light(texture);
    window.background.see_through(Some(texture));
}

const SCENES: &[Scene] = &[
    ("dots", |window| behind(window, Texture::Dots)),
    ("dither", |window| behind(window, Texture::Dither)),
    ("grain", |window| behind(window, Texture::Grain)),
    ("smoke", |window| behind(window, Texture::Smoke)),
    ("glass", |window| behind(window, Texture::Glass)),
    ("lines", |window| behind(window, Texture::Lines)),
    ("silver", |window| window.style.theme = Theme::Silver),
    ("white", |window| window.style.theme = Theme::White),
    ("graphite", |window| window.style.theme = Theme::Graphite),
    ("black", |window| window.style.theme = Theme::Black),
    ("duo", |window| {
        window.style.theme = Theme::Duo;
        window.menu = Some(Menu::Only);
    }),
    ("appearance", |window| window.over = Some(Over::Appearance)),
    ("appearance-black", |window| {
        window.style.theme = Theme::Black;
        window.over = Some(Over::Appearance);
    }),
    ("find", |window| window.over = Some(Over::Find)),
    ("home", |window| window.shown = None),
    ("ask", |window| {
        window.shown = Some("cart".to_owned());
        window.tale.talk = vec![Part::You {
            words: "Fix the flaky cart test.".to_owned(),
            note: None,
            id: String::new(),
        }];
        window.tale.ask = Some(Ask {
            number: 1,
            title: "Update tokio to a newer version?".to_owned(),
            detail: "Builder needs to download it from index.crates.io, a site this session has not used before."
                .to_owned(),
            always: true,
        });
    }),
    ("menu-mode", |window| window.menu = Some(Menu::Mode)),
    ("menu-model", |window| window.menu = Some(Menu::Model)),
    ("menu-effort", |window| window.menu = Some(Menu::Effort)),
    ("menu-only", |window| window.menu = Some(Menu::Only)),
    ("cards-half", |window| {
        window.board.resize(Widget::Changes, Size::Half);
        window.board.resize(Widget::ToDo, Size::Half);
    }),
    ("cards-half-black", |window| {
        window.style.theme = Theme::Black;
        window.board.resize(Widget::Changes, Size::Half);
        window.board.resize(Widget::ToDo, Size::Half);
    }),
    ("cards-new", |window| {
        window.tale = Tale::default();
        window.room = None;
        if let Some(session) = window.sessions.first_mut() {
            session.standing = Standing::Ready;
        }
    }),
    ("changes", |window| {
        window.view = View::Changes;
        window.file = Some("src/webhooks.rs".to_owned());
    }),
    ("changes-black", |window| {
        window.style.theme = Theme::Black;
        window.view = View::Changes;
        window.file = Some("src/webhooks.rs".to_owned());
    }),
    ("menu-commit", |window| window.menu = Some(Menu::Commit)),
    ("menu-card", |window| window.menu = Some(Menu::Card(Widget::Changes))),
    ("menu-project", |window| {
        window.shown = None;
        window.menu = Some(Menu::Project);
    }),
    ("answers", |window| window.tale.talk = states::answers()),
    ("answers-black", |window| {
        window.style.theme = Theme::Black;
        window.tale.talk = states::answers();
    }),
    ("errors", |window| window.tale.talk = states::errors()),
    ("errors-black", |window| {
        window.style.theme = Theme::Black;
        window.tale.talk = states::errors();
    }),
    ("notes", |window| window.tale.talk = states::notes()),
    ("notes-black", |window| {
        window.style.theme = Theme::Black;
        window.tale.talk = states::notes();
    }),
    ("long", |window| {
        window.tale.talk = (0..2000).flat_map(|_| talk()).collect()
    }),
];

/// The time of the sample, in its own count of seconds.
const NOW: i64 = 100_000;

fn main() {
    ezcode::app(sample, SCENES).run();
}
