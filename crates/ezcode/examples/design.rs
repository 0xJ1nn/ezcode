//! The window with the sample session of the design, to compare the two and to try the window without a server.
//!
//!   cargo run -p ezcode --example design
//!   cargo run -p ezcode --example design -- --scene silver --size 1440x900 --scale 2 --snap window.png
#![forbid(unsafe_code)]

use ezcode::session::{Block, Changed, Choices, Outcome, Part, Role, Row, Run, Standing, Step};
use ezcode::{Background, Scene, Texture, Theme, Window};

fn row(id: &str, title: &str, below: &str, ago: &str, standing: Standing) -> Row {
    let [id, title, below, ago] = [id, title, below, ago].map(str::to_owned);
    Row {
        id,
        title,
        below,
        ago,
        standing,
    }
}

fn step(role: Role, what: &str, more: &str, took: &str, outcome: Outcome) -> Step {
    let [what, more, took] = [what, more, took].map(str::to_owned);
    Step {
        role,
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
        row(
            "cart",
            "Fix the flaky cart test",
            "Wants to update a package",
            "6m",
            Standing::NeedsYou,
        ),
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
            Outcome::Failed("2 failed".to_owned()),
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
            "2:28",
            Outcome::Running,
        ),
    ];
    Part::Steps {
        head: "Working for 18 min".to_owned(),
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
    let points = vec![
        vec![
            strong("Repeats are safe."),
            plain(" The same event is stored once, in "),
            Run::Code("webhook_events".to_owned()),
            plain("."),
        ],
        vec![
            strong("Answers are fast."),
            plain(" The receiver replies first and works later."),
        ],
        vec![strong("Retries wait."), plain(" One second, then two, then four.")],
    ];
    let last = "Webhooks work end to end. Three things to know while the last tests run:";
    vec![
        Part::You {
            words: "Add billing webhooks and make retries safe.".to_owned(),
            note: None,
        },
        Part::Answer(vec![Block::Text(first)]),
        steps(),
        Part::Answer(vec![Block::Text(vec![plain(last)]), Block::List(points)]),
        files(),
    ]
}

fn sample() -> Window {
    let choices = Choices {
        mode: "Build".to_owned(),
        crew: "Build & Check".to_owned(),
        model: "GLM-5.4".to_owned(),
        provider: "Z.ai".to_owned(),
        effort: "Max".to_owned(),
        level: (3, 3),
    };
    let mut window = Window::new(Theme::Silver, Some(Texture::Pixels), choices);
    window.name = "Alex Morgan".to_owned();
    window.sessions = sessions();
    window.shown = Some("hooks".to_owned());
    window.talk = talk();
    window.working_for = "2:28".to_owned();
    window.hint = "Add something, or change direction\u{2026}".to_owned();
    window
}

const SCENES: &[Scene] = &[
    ("dots", |window| {
        window.background = Background::new(Some(Texture::Dots))
    }),
    ("dither", |window| {
        window.background = Background::new(Some(Texture::Dither))
    }),
    ("grain", |window| {
        window.background = Background::new(Some(Texture::Grain))
    }),
    ("smoke", |window| {
        window.background = Background::new(Some(Texture::Smoke))
    }),
    ("glass", |window| {
        window.background = Background::new(Some(Texture::Glass))
    }),
    ("lines", |window| {
        window.background = Background::new(Some(Texture::Lines))
    }),
    ("silver", |window| window.theme = Theme::Silver),
    ("white", |window| window.theme = Theme::White),
    ("graphite", |window| window.theme = Theme::Graphite),
    ("black", |window| window.theme = Theme::Black),
    ("long", |window| window.talk = (0..2000).flat_map(|_| talk()).collect()),
];

fn main() {
    ezcode::app(sample, SCENES).run();
}
