//! What a person, a keyboard and a screen reader get from the window.

use ez_protocol::{Effort, Event, PermissionMode};
use ezcode::session::{Block, Choices, Kind, Outcome, Part, Role, Row, Run, Standing, Step};
use ezcode::{Background, Behind, Size, Style, Tale, Texture, Widget, Window, app};
use rune::rune_json::Value;
use rune::{ChromeInsets, Env, Key, KeyEvent, Runtime, clipboard};

const FRAME: f64 = 1.0 / 60.0;

fn small() -> Window {
    let choices = Choices {
        mode: PermissionMode::Build,
        crew: None,
        model: "GLM-5.4".to_owned(),
        provider: "Z.ai".to_owned(),
        effort: Effort::High,
        levels: vec![Effort::Low, Effort::High, Effort::Max],
    };
    let style = Style {
        behind: Behind::Light(Texture::Dots),
        ..Style::default()
    };
    let mut window = Window::new(style, Texture::Dots, choices);
    window.name = "Alex Morgan".to_owned();
    window.sessions = vec![
        Row {
            id: "a".to_owned(),
            title: "Add webhooks".to_owned(),
            project: "checkout".to_owned(),
            waits: None,
            ago: "2m".to_owned(),
            standing: Standing::Working,
        },
        Row {
            id: "b".to_owned(),
            title: "Fix the cart".to_owned(),
            project: "checkout".to_owned(),
            waits: None,
            ago: "1h".to_owned(),
            standing: Standing::Done,
        },
    ];
    window.shown = Some("a".to_owned());
    let step = Step {
        kind: Kind::Crew(Role::Scout),
        call: String::new(),
        what: "Read the project".to_owned(),
        more: String::new(),
        took: "4 s".to_owned(),
        outcome: Outcome::Plain,
    };
    window.tale.talk = vec![
        Part::You {
            words: "Make retries safe.".to_owned(),
            note: None,
            id: String::new(),
        },
        Part::Steps {
            took: Some("1 min".to_owned()),
            since: None,
            steps: vec![step],
            open: true,
        },
        Part::Answer(vec![Block::Text(vec![Run::Plain("Retries wait now.".to_owned())])]),
    ]
    .into();
    window
}

fn long() -> Window {
    let mut window = small();
    window.tale.talk = (0..20_000)
        .map(|at| Part::You {
            words: format!("Message {at}"),
            note: None,
            id: String::new(),
        })
        .collect();
    window
}

fn at_rest() -> Window {
    let mut window = small();
    for session in &mut window.sessions {
        session.standing = Standing::Done;
    }
    window.background = Background::new(None);
    window
}

fn opened(first: fn() -> Window) -> Runtime<Window> {
    let mut window = app(first, &[]).headless_runtime((1200.0, 800.0), Env::new(true, 1.0));
    for _ in 0..10 {
        window.frame(FRAME);
    }
    window
}

fn collect(node: &Value, role: &str, all: &mut Vec<String>) {
    let text = |key: &str| node.get(key).and_then(Value::as_str);
    if text("role") == Some(role) {
        all.push(text("name").unwrap_or_default().to_owned());
    }
    for child in node.get("children").and_then(Value::as_array).into_iter().flatten() {
        collect(child, role, all);
    }
}

/// The names a screen reader says for everything with this role.
fn names(window: &Runtime<Window>, role: &str) -> Vec<String> {
    let mut all = Vec::new();
    collect(&window.accessibility_json(), role, &mut all);
    all
}

#[test]
fn a_screen_reader_can_name_every_control() {
    let window = opened(small);
    let buttons = names(&window, "button");
    assert!(
        buttons.iter().all(|name| !name.is_empty()),
        "a button has no name: {buttons:?}"
    );
    for name in [
        "Hide sidebar",
        "Send",
        "Add webhooks, checkout, Working",
        "Model: GLM-5.4, Z.ai",
        "Effort: High",
    ] {
        assert!(
            buttons.iter().any(|button| button == name),
            "no button is called {name}: {buttons:?}"
        );
    }
    assert!(names(&window, "status").contains(&"Add webhooks, Working".to_owned()));
    assert_eq!(names(&window, "log"), ["Conversation"]);
}

#[test]
fn return_sends_what_was_typed() {
    let mut window = opened(small);
    window.click("message");
    for letter in "Now the docs".chars() {
        window.key(KeyEvent::from(Key::Text(letter.to_string())));
        window.frame(FRAME);
    }
    assert_eq!(window.state.typed.text.to_string(), "Now the docs");
    window.key(KeyEvent::from(Key::Enter));
    window.frame(FRAME);
    let note = Some("Will be read after this step");
    assert_eq!(
        window.state.tale.talk.last(),
        Some(&Part::You {
            words: "Now the docs".to_owned(),
            note,
            id: String::new(),
        })
    );
    assert!(window.state.typed.text.is_empty());
}

#[test]
fn nothing_is_sent_when_nothing_is_typed() {
    let mut window = opened(small);
    window.click("send");
    assert_eq!(window.state.tale.talk.len(), 3);
}

#[test]
fn the_steps_close_and_open_again() {
    let mut window = opened(small);
    let shows = |window: &Runtime<Window>| names(window, "label").iter().any(|name| name == "Read the project");
    assert!(shows(&window));
    window.click("steps-1");
    assert!(!shows(&window));
    window.click("steps-1");
    assert!(shows(&window));
}

#[test]
fn the_left_side_hides_and_comes_back() {
    let mut window = opened(small);
    window.click("hide-side");
    assert!(!window.state.side);
    window.click("show-side");
    assert!(window.state.side);
}

#[test]
fn another_session_shows_when_it_is_chosen() {
    let mut window = opened(small);
    window.click("session-b");
    assert!(names(&window, "status").contains(&"Fix the cart, Done".to_owned()));
}

#[test]
fn a_long_conversation_builds_only_what_is_in_view() {
    let window = opened(long);
    let built = names(&window, "label")
        .into_iter()
        .filter(|name| name.starts_with("Message "))
        .collect::<Vec<_>>();
    assert_eq!(
        built.last().map(String::as_str),
        Some("Message 19999"),
        "it opens at the end"
    );
    assert!(built.len() < 60, "{} messages were built", built.len());
}

#[test]
fn work_goes_on_moving() {
    assert!(opened(small).next_wake().is_some());
}

#[test]
fn nothing_moves_when_the_system_asks_for_less_motion() {
    let mut window = app(small, &[]).headless_runtime((1200.0, 800.0), Env::new(true, 1.0));
    window.set_system_reduced_motion(true);
    for _ in 0..10 {
        window.frame(FRAME);
    }
    assert_eq!(window.next_wake(), None);
}

#[test]
fn a_window_at_rest_asks_for_nothing() {
    let window = opened(at_rest);
    assert_eq!(window.next_wake(), None);
}

#[test]
fn a_menu_stays_open_until_something_is_chosen_or_it_is_left() {
    for key in ["mode", "model", "effort"] {
        let mut window = opened(small);
        window.click(key);
        assert!(window.state.menu.is_some(), "{key} opens a menu");
        for at in 0..300 {
            window.frame(FRAME);
            assert!(window.state.menu.is_some(), "{key} closed by itself in frame {at}");
        }
        window.key(KeyEvent::from(Key::Escape));
        window.frame(FRAME);
        assert!(window.state.menu.is_none(), "Escape closes {key}");
    }
}

#[test]
fn the_panel_is_there_where_it_has_room_and_opens_over_the_conversation_elsewhere() {
    let panel = |window: &Runtime<Window>| names(window, "complementary").contains(&"Side panel".to_owned());
    let mut wide = opened(small);
    assert!(panel(&wide));
    wide.click("panel");
    wide.frame(FRAME);
    assert!(!panel(&wide), "its button closes it");

    let mut narrow = app(small, &[]).headless_runtime((1000.0, 800.0), Env::new(true, 1.0));
    for _ in 0..10 {
        narrow.frame(FRAME);
    }
    assert!(!panel(&narrow));
    let mut keys = KeyEvent::from(Key::Command('.'));
    keys.mods.cmd = true;
    narrow.key(keys);
    narrow.frame(FRAME);
    assert!(panel(&narrow), "its keys open it");
}

#[test]
fn a_card_changes_its_size_and_its_place_from_its_menu() {
    let mut window = opened(small);
    let cards = |window: &Runtime<Window>| {
        let all = names(window, "region");
        let is_card = |name: &String| Widget::ALL.iter().any(|widget| widget.name() == name);
        all.into_iter().filter(is_card).collect::<Vec<_>>()
    };
    assert_eq!(
        cards(&window),
        ["Now", "Changes", "To do", "Context", "Spend", "Commits"]
    );
    window.click("more-to-do");
    window.frame(FRAME);
    window.click("card-up");
    window.frame(FRAME);
    assert_eq!(
        cards(&window),
        ["Now", "To do", "Changes", "Context", "Spend", "Commits"]
    );
    window.click("more-to-do");
    window.frame(FRAME);
    window.click("size-Half");
    window.frame(FRAME);
    assert_eq!(window.state.board.size(Widget::ToDo), Size::Half);
    assert!(window.state.menu.is_none());
}

#[test]
fn the_buttons_of_the_window_cover_none_of_ours() {
    let mut window = opened(small);
    window.click("panel");
    // The side panel glides away first.
    for _ in 0..60 {
        window.frame(FRAME);
    }
    let end = |window: &Runtime<Window>| {
        let all = window.elements();
        let button = all.iter().find(|one| one.key.as_deref() == Some("panel"));
        button.map(|button| button.rect[0] + button.rect[2])
    };
    assert_eq!(end(&window), Some(1180.0));
    window.set_chrome_insets(ChromeInsets::new(0.0, 138.0, 48.0));
    window.frame(FRAME);
    let end = end(&window);
    assert!(
        end.is_some_and(|end| end <= 1200.0 - 138.0),
        "the last button ends at {end:?}"
    );
}

fn told() -> Window {
    let mut window = at_rest();
    let text = "```src/a.rs\nlet a = 1;\n```\n\n```sh\ncargo test\n```\n\n| Name | Time |\n|---|---|\n| one | 2 ms |\n";
    let answer = Event::MessageDelta {
        session_id: "a".to_owned(),
        message_id: String::new(),
        text: text.to_owned(),
    };
    window.tale = Tale::default();
    window.tale.apply(answer, None);
    window.tale.read_answer();
    window
}

#[test]
fn each_code_card_copies_its_own_lines() {
    let board = clipboard::memory();
    let mut window = opened(told);
    window.use_clipboard(&board);
    for (card, lines) in [("block-0-0", "let a = 1;"), ("block-0-1", "cargo test")] {
        window.click(&format!("{card}/copy"));
        window.frame(FRAME);
        let copied = board.content().map(|content| content.text().to_owned());
        assert_eq!(copied.as_deref(), Some(lines));
    }
    assert!(names(&window, "status").contains(&"Copied".to_owned()));
}

#[test]
fn a_table_says_its_heads_and_its_cells() {
    let window = opened(told);
    assert_eq!(names(&window, "column-header").len(), 2);
    assert_eq!(names(&window, "cell").len(), 2);
}
