//! The scene on Home: the same one for a whole run, in the colours of the look, still when motion is off.

use ez_core::{Look, Motion};
use ez_motion::scenes::SCENES;
use ez_protocol::ModelId;
use ez_tui::screens::render;
use ez_tui::store::{AppState, HomeScene, SavedSession, Screen};
use ez_tui::theme::Palette;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

fn home(scene: usize, look: Look) -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Home, "~/checkout", model);
    state.scene = HomeScene::of(&SCENES[scene]);
    state.look = look;
    state
}

fn draw(state: &mut AppState, width: u16, height: u16) -> Buffer {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    render(&mut buf, area, state);
    buf
}

/// The rows between the header and the line that names the folder.
fn scene_rows(buf: &Buffer) -> Vec<String> {
    let row = |y: u16| -> String { (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect() };
    let rows: Vec<String> = (1..buf.area.height).map(row).collect();
    let end = rows.iter().position(|row| row.contains("~/checkout")).unwrap_or(0);
    rows[..end].to_vec()
}

#[test]
fn every_scene_shows_on_home_and_leaves_the_rest_alone() {
    for index in 0..SCENES.len() {
        for (width, height) in [(80, 24), (120, 36), (160, 46)] {
            let mut state = home(index, Look::Term16);
            state.sessions = (0..8).map(saved).collect();
            let buf = draw(&mut state, width, height);
            let rows = scene_rows(&buf);
            let filled = rows.iter().filter(|row| !row.trim().is_empty()).count();
            let name = state.scene.id();
            assert!(filled >= 4, "{name} at {width}x{height}: {filled} rows");
            assert!(rows[0].trim().is_empty(), "{name} touches the header");
            assert_eq!(state.home_rows, if height < 34 { 3 } else { 6 }, "{name}");
        }
    }
}

fn saved(number: usize) -> SavedSession {
    SavedSession {
        id: format!("s-{number}"),
        title: format!("session {number}"),
        folder: "/work/checkout".to_owned(),
        model: "fake/scripted".to_owned(),
        turns: 1,
        active_at: 0,
    }
}

#[test]
fn a_scene_uses_only_the_colours_of_the_look() {
    for look in [Look::Term16, Look::Mono] {
        let pal = Palette::for_look(look);
        let own = [pal.ink, pal.text, pal.dim, pal.acc];
        for index in 0..SCENES.len() {
            let mut state = home(index, look);
            let buf = draw(&mut state, 120, 36);
            let end = 1 + scene_rows(&buf).len() as u16;
            let colors: Vec<Color> = (1..end)
                .flat_map(|y| (0..120).map(move |x| (x, y)))
                .filter(|at| buf[*at].symbol() != " ")
                .map(|at| buf[at].fg)
                .collect();
            assert!(colors.contains(&pal.acc), "{} shows no ez", state.scene.id());
            assert!(colors.iter().all(|color| own.contains(color)), "{}", state.scene.id());
        }
    }
}

#[test]
fn a_scene_moves_only_with_full_motion() {
    let mut state = home(0, Look::Void);
    let first = draw(&mut state, 120, 36);
    state.tick_ms = 3_000;
    assert_ne!(draw(&mut state, 120, 36), first);
    for motion in [Motion::Calm, Motion::Off] {
        state.motion = motion;
        assert_eq!(draw(&mut state, 120, 36), first);
    }
}

#[test]
fn a_window_too_low_for_a_scene_still_shows_the_prompt() {
    let mut state = home(0, Look::Void);
    let buf = draw(&mut state, 60, 14);
    let rows = scene_rows(&buf);
    assert!(rows.iter().all(|row| row.trim().is_empty()), "{rows:#?}");
    let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
    assert!(text.contains("ez ›"), "{text}");
}

#[test]
fn a_number_drawn_at_random_picks_the_scene() {
    let count = SCENES.len() as u64;
    let picked = [0, 1, count - 1, count].map(|number| HomeScene::new(number).id());
    assert_eq!(picked, [0, 1, SCENES.len() - 1, 0].map(|index| SCENES[index].id));
}
