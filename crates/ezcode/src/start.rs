//! Opens the window on the user's sessions.

use std::path::PathBuf;
use std::sync::Arc;

use rune::{App, MenuItem, Shortcut, Tx};

use ez_protocol::{Effort, Environment, PermissionMode};

use crate::app;
use crate::background::{Background, TEXTURES};
use crate::live::{Live, clock};
use crate::look::Theme;
use crate::server::Server;
use crate::session::Choices;
use crate::window::Window;

type Waker = Arc<dyn Fn() + Send + Sync>;

/// Runs the app until its window closes. The sessions go on without it.
pub fn run() {
    let app = app::from(first, &[], |spec| spec.setup = Some(connect));
    let menu = [
        item("New Session", "mod+n", Window::new_session),
        item("Open Folder\u{2026}", "mod+o", Window::open_folder),
        item("Stop", "", |window, _| window.stop()),
    ];
    menu.into_iter().fold(app, App::menu_item).run();
}

fn item(name: &str, keys: &str, does: fn(&mut Window, &mut Tx)) -> MenuItem<Window> {
    let item = MenuItem::new(name, does).menu("Session");
    match keys.parse::<Shortcut>() {
        Ok(keys) => item.key_equivalent(keys),
        Err(_) => item,
    }
}

fn first() -> Window {
    let choices = Choices {
        mode: PermissionMode::default(),
        crew: None,
        model: String::new(),
        provider: String::new(),
        effort: Effort::default(),
        levels: Vec::new(),
    };
    let now = clock();
    // Another texture each time the app opens.
    let texture = TEXTURES.get(now.unsigned_abs() as usize % TEXTURES.len()).copied();
    let mut window = Window::new(Theme::Silver, texture, choices);
    window.background = Background::new(texture);
    window.seconds = now;
    window
}

fn connect(window: &mut Window, wake: Waker) {
    let env = Environment::current();
    window.name = env
        .get("USER")
        .or_else(|| env.get("USERNAME"))
        .unwrap_or_default()
        .to_owned();
    // Opened from a folder in a terminal, it works there. From the Dock it has no folder of its own.
    let here = std::env::current_dir().ok().filter(|folder| folder.parent().is_some());
    window.project.clone_from(&here);
    let home = env.get("HOME").or_else(|| env.get("USERPROFILE")).map(PathBuf::from);
    let folder = here.or(home).unwrap_or_else(|| PathBuf::from("/"));
    let server = Server::open(engine(&env), folder, env, move || wake());
    window.live = Some(Live::new(Box::new(server)));
}

/// The `ez` that runs the sessions: the one that came with this app, else the one on the path.
fn engine(env: &Environment) -> Option<PathBuf> {
    let name = if cfg!(windows) { "ez.exe" } else { "ez" };
    let beside = std::env::current_exe()
        .ok()
        .and_then(|own| Some(own.parent()?.join(name)));
    let paths = env.get("PATH").unwrap_or_default();
    let mut all = beside
        .into_iter()
        .chain(std::env::split_paths(paths).map(|folder| folder.join(name)));
    all.find(|file| file.is_file())
}
