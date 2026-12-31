use std::path::PathBuf;

use rune::{Env, Key, KeyEvent, Runtime};

use ez_protocol::{Effort, PermissionMode};

use crate::app::app;
use crate::background::Texture;
use crate::look::Theme;
use crate::session::Choices;
use crate::style::{Accent, Behind, Spacing, Style};
use crate::window::Window;

fn empty() -> Window {
    let choices = Choices {
        mode: PermissionMode::Ask,
        crew: None,
        model: String::new(),
        provider: String::new(),
        effort: Effort::Medium,
        levels: Vec::new(),
    };
    Window::new(Style::default(), Texture::Dots, choices)
}

/// A window with the sheet open, and the file it keeps its look in.
fn open(name: &str) -> (Runtime<Window>, PathBuf) {
    let file = std::env::temp_dir().join(format!("ezcode-look-{}-{name}.json", std::process::id()));
    let mut window = app(empty, &[]).headless_runtime((1200.0, 900.0), Env::new(true, 1.0));
    window.state.kept = Some(file.clone());
    frames(&mut window);
    window.click("appearance");
    frames(&mut window);
    (window, file)
}

fn frames(window: &mut Runtime<Window>) {
    for _ in 0..3 {
        window.frame(1.0 / 60.0);
    }
}

#[test]
fn what_you_choose_shows_at_once_and_is_kept() -> std::io::Result<()> {
    let (mut window, file) = open("choose");
    for key in [
        "choose-Black and white",
        "choose-Smoke",
        "accent-Ice",
        "spacing-Compact",
    ] {
        window.click(key);
        frames(&mut window);
    }
    let style = Style {
        theme: Theme::Duo,
        behind: Behind::Light(Texture::Smoke),
        accent: Accent::Ice,
        spacing: Spacing::Compact,
        ..Style::default()
    };
    assert_eq!(window.state.style, style);
    assert_eq!(Style::read(&file), style);
    window.click("reset-look");
    frames(&mut window);
    assert_eq!(Style::read(&file), Style::default());
    std::fs::remove_file(&file)
}

#[test]
fn a_slider_moves_with_the_keyboard() -> std::io::Result<()> {
    let (mut window, file) = open("slide");
    // A press in its middle gives it the keyboard.
    window.click("slide-Corners");
    frames(&mut window);
    assert_eq!(window.state.style.corners, 75);
    window.key(KeyEvent::from(Key::Right));
    frames(&mut window);
    assert_eq!(window.state.style.corners, 76);
    window.key(KeyEvent::from(Key::Home));
    frames(&mut window);
    assert_eq!(Style::read(&file).corners, 0);
    std::fs::remove_file(&file)
}

#[test]
fn the_sheet_closes_with_escape() {
    let (mut window, _) = open("close");
    assert!(window.state.over.is_some());
    window.key(KeyEvent::from(Key::Escape));
    frames(&mut window);
    assert!(window.state.over.is_none());
}
