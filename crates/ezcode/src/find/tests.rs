use rune::{Env, Key, KeyEvent, Mods, Runtime};

use ez_protocol::{Effort, PermissionMode};

use crate::app::app;
use crate::background::Texture;
use crate::look::Theme;
use crate::over::Over;
use crate::session::{Choices, Row, Standing};
use crate::style::Style;
use crate::window::Window;

fn sample() -> Window {
    let choices = Choices {
        mode: PermissionMode::Ask,
        crew: None,
        model: String::new(),
        provider: String::new(),
        effort: Effort::Medium,
        levels: Vec::new(),
    };
    let mut window = Window::new(Style::default(), Texture::Dots, choices);
    let sessions = [("a", "Fix the cart", "checkout"), ("b", "Read the tiles", "atlas")];
    window.sessions = sessions
        .map(|(id, title, project)| Row {
            id: id.to_owned(),
            title: title.to_owned(),
            project: project.to_owned(),
            waits: None,
            ago: String::new(),
            standing: Standing::Done,
        })
        .into();
    window
}

/// A window with the search open.
fn open() -> Runtime<Window> {
    let mut window = app(sample, &[]).headless_runtime((1200.0, 900.0), Env::new(true, 1.0));
    frames(&mut window);
    window.click("go-Search");
    frames(&mut window);
    window
}

fn frames(window: &mut Runtime<Window>) {
    for _ in 0..3 {
        window.frame(1.0 / 60.0);
    }
}

fn press(window: &mut Runtime<Window>, key: Key) {
    window.key(KeyEvent::from(key));
    frames(window);
}

fn types(window: &mut Runtime<Window>, words: &str) {
    for letter in words.chars() {
        press(window, Key::Text(letter.to_string()));
    }
}

#[test]
fn a_session_is_found_by_its_project_and_opened() {
    let mut window = open();
    types(&mut window, "ATLAS");
    press(&mut window, Key::Enter);
    assert_eq!(window.state.shown.as_deref(), Some("b"));
    assert_eq!(window.state.over, None);
}

#[test]
fn arrows_go_round_and_a_theme_leaves_the_search_open() {
    let mut window = open();
    types(&mut window, "theme:");
    press(&mut window, Key::Enter);
    assert_eq!(window.state.style.theme, Theme::Black);
    press(&mut window, Key::Up);
    press(&mut window, Key::Enter);
    assert_eq!(window.state.style.theme, Theme::Duo);
    press(&mut window, Key::Down);
    press(&mut window, Key::Enter);
    assert_eq!(window.state.style.theme, Theme::Black);
    assert_eq!(window.state.over, Some(Over::Find));
}

#[test]
fn nothing_happens_when_nothing_is_found() {
    let mut window = open();
    types(&mut window, "zzz");
    press(&mut window, Key::Down);
    press(&mut window, Key::Enter);
    assert_eq!(window.state.over, Some(Over::Find));
    press(&mut window, Key::Escape);
    assert_eq!(window.state.over, None);
}

#[test]
fn its_keys_open_it_and_close_it() {
    let mut window = open();
    let keys = || KeyEvent {
        key: Key::Command('k'),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    };
    window.key(keys());
    frames(&mut window);
    assert_eq!(window.state.over, None);
    window.key(keys());
    frames(&mut window);
    assert_eq!(window.state.over, Some(Over::Find));
}
