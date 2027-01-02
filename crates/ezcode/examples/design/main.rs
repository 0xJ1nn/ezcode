//! The window with the sample session of the design, to compare the two and to try the window without a server.
//!
//!   cargo run -p ezcode --example design
//!   cargo run -p ezcode --example design -- --scene silver --size 1440x900 --scale 2 --snap window.png
#![forbid(unsafe_code)]

mod crew_scenes;
mod plan_mode;
mod states;
mod talk;

use std::path::PathBuf;

use ez_client::reading::{TodoItem, TodoStatus};
use ez_protocol::{
    ChangedFile, Commit, Commits, Cost, Effort, FileDiff, FileKind, KeyCheck, ModelId, PermissionMode, Spend,
};
use ezcode::session::{Ask, Choices, Part, Row, Standing};
use ezcode::{
    Behind, Diff, Facts, Menu, NoModels, Offer, Over, Said, Scene, Size, Style, Tale, Texture, Theme, View, Widget,
    Window,
};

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

/// The files of the sample's project.
const FILES: [&str; 11] = [
    "Cargo.toml",
    "README.md",
    "RELEASE.md",
    "migrations/0012_webhook_events.sql",
    "src/main.rs",
    "src/orders.rs",
    "src/retry.rs",
    "src/routes.rs",
    "src/webhooks.rs",
    "tests/cart.rs",
    "tests/webhooks.rs",
];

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

/// The commits of the design: 24 weeks, the last day is today.
fn commits() -> Commits {
    const DAYS: &str = "0102010201020102010200121000132010024311030131200025412013102001432100123041035210202431400135201002341301125310014302102541310023401003125200143110263102";
    let recent = [2, 6, 3, 1, 0, 2, 0, 5, 3, 8, 0, 2, 3, 3];
    let last = [
        ("Fix the first retry delay", "14:13"),
        ("Store webhook events", "14:09"),
        ("Round cart totals once", "11:40"),
        ("Pin sqlx to 0.8", "Sat"),
    ];
    let commit = |(subject, when): (&str, &str)| Commit {
        subject: subject.to_owned(),
        when: when.to_owned(),
    };
    let days = DAYS.chars().filter_map(|day| day.to_digit(10));
    Commits {
        per_day: days.chain(recent).collect(),
        last: last.map(commit).into(),
    }
}

/// What the session and the last seven days cost in the design.
fn spend() -> Spend {
    let cost = |cents: u64| Cost {
        micro_usd: cents * 10_000,
        partly: false,
    };
    Spend {
        session: cost(42),
        days: [110, 42, 0, 81, 132, 64, 96].map(cost).into(),
    }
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
    window.tale.talk = talk::talk().into();
    window.tale.since = Some(NOW - 1106);
    window.tale.facts = facts();
    window.tale.commits = Some(commits());
    window.tale.spend = Some(spend());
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
        }]
        .into();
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
    ("files", |window| {
        window.view = View::Files;
        window.tale.fill_tree(FILES.map(str::to_owned).into());
    }),
    ("files-black", |window| {
        window.style.theme = Theme::Black;
        window.view = View::Files;
        window.tale.fill_tree(FILES.map(str::to_owned).into());
    }),
    ("commits", |window| {
        for widget in [Widget::Now, Widget::Changes, Widget::ToDo] {
            window.board.remove(widget);
        }
    }),
    ("widgets", |window| window.over = Some(Over::Widgets)),
    ("widgets-black", |window| {
        window.style.theme = Theme::Black;
        window.over = Some(Over::Widgets);
    }),
    ("menu-commit", |window| window.menu = Some(Menu::Commit)),
    ("menu-card", |window| window.menu = Some(Menu::Card(Widget::Changes))),
    ("menu-project", |window| {
        window.shown = None;
        window.menu = Some(Menu::Project);
    }),
    ("answers", |window| window.tale.talk = states::answers().into()),
    ("answers-black", |window| {
        window.style.theme = Theme::Black;
        window.tale.talk = states::answers().into();
    }),
    ("again", states::again),
    ("errors", |window| window.tale.talk = states::errors().into()),
    ("errors-black", |window| {
        window.style.theme = Theme::Black;
        window.tale.talk = states::errors().into();
    }),
    ("plan", plan_mode::open),
    ("plan-black", |window| {
        window.style.theme = Theme::Black;
        plan_mode::open(window);
    }),
    ("plan-edit", plan_mode::edit),
    ("plan-edit-black", |window| {
        window.style.theme = Theme::Black;
        plan_mode::edit(window);
    }),
    ("plan-accepted", plan_mode::accepted),
    ("plan-accepted-black", |window| {
        window.style.theme = Theme::Black;
        plan_mode::accepted(window);
    }),
    ("plan-away", plan_mode::put_away),
    ("providers", states::providers),
    ("providers-black", |window| {
        window.style.theme = Theme::Black;
        states::providers(window);
    }),
    ("key", |window| states::key(window, Said::Nothing)),
    ("key-asked", |window| states::key(window, Said::Asked)),
    ("key-refused", |window| states::heard(window, KeyCheck::Refused(401))),
    ("key-works", |window| states::heard(window, KeyCheck::Works)),
    ("key-works-black", |window| {
        window.style.theme = Theme::Black;
        states::heard(window, KeyCheck::Works);
    }),
    ("key-unknown", |window| {
        states::heard(window, KeyCheck::Unknown("no connection".to_owned()));
    }),
    ("server", states::server),
    ("models-none", |window| states::no_models(window, NoModels::NoProvider)),
    ("models-loading", |window| states::no_models(window, NoModels::Loading)),
    ("models-lost", |window| {
        states::no_models(window, NoModels::NotLoaded("no connection".to_owned()));
    }),
    ("models-empty", |window| {
        states::no_models(window, NoModels::NoneHere("Ollama".to_owned()));
    }),
    ("notes", |window| window.tale.talk = states::notes().into()),
    ("notes-black", |window| {
        window.style.theme = Theme::Black;
        window.tale.talk = states::notes().into();
    }),
    ("crew", crew_scenes::crew),
    ("chats", crew_scenes::chats),
    ("extensions", crew_scenes::extensions),
    ("themes", crew_scenes::themes),
    ("needs", crew_scenes::needs),
    ("long", |window| {
        window.tale.talk = (0..2000).flat_map(|_| talk::talk()).collect()
    }),
];

/// The time of the sample, in its own count of seconds.
const NOW: i64 = 100_000;

fn main() {
    ezcode::app(sample, SCENES).run();
}
