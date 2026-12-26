//! The scenes of Home compared with the frames of their design.

use std::collections::BTreeSet;

use ez_motion::Tone;
use ez_motion::scenes::{FRAMES, LEAST_ROWS, SCENES, Scene, pick};

/// The frames that are checked in: the one a scene starts with, and one from the middle of its loop.
const PINNED: [u64; 2] = [17, 50];

fn design(scene: &Scene) -> String {
    let path = format!("{}/tests/scenes/{}.txt", env!("CARGO_MANIFEST_DIR"), scene.id);
    let text = std::fs::read_to_string(&path);
    assert!(text.is_ok(), "missing design {path}: {text:?}");
    text.unwrap_or_default()
}

#[test]
fn every_scene_matches_its_design() {
    for scene in &SCENES {
        let (cols, rows) = scene.size(76, 12);
        let mut drawn = String::new();
        for number in PINNED {
            let frame = scene.frame(number, cols, rows);
            for (cells, tones) in frame.to_plain_text().lines().zip(frame.to_tone_text().lines()) {
                drawn.push_str(&format!("{cells}|{tones}|\n"));
            }
        }
        assert_eq!(drawn, design(scene), "{}", scene.id);
    }
}

#[test]
fn every_scene_starts_with_ez_in_sight() {
    for scene in &SCENES {
        for (width, height) in [(156, 30), (116, 17), (76, 8)] {
            let (cols, rows) = scene.size(width, height);
            assert!(rows >= LEAST_ROWS && rows <= height && cols <= width, "{}", scene.id);
            let frame = scene.frame(PINNED[0], cols, rows);
            assert_eq!((frame.width, frame.height), (cols, rows));
            let mut cells = frame.rows.iter().flatten();
            let seen = cells.any(|cell| cell.ch != ' ' && cell.tone == Tone::Accent);
            assert!(seen, "{} at {width}x{height}", scene.id);
        }
    }
}

#[test]
fn a_loop_leads_back_to_its_start() {
    for scene in &SCENES {
        let (cols, rows) = scene.size(76, 6);
        assert_eq!(
            scene.frame(FRAMES, cols, rows),
            scene.frame(0, cols, rows),
            "{}",
            scene.id
        );
    }
}

#[test]
fn any_size_can_be_asked_for() {
    for scene in &SCENES {
        assert_eq!(scene.size(200, LEAST_ROWS - 1), (0, 0));
        assert_eq!(scene.size(4, 80), (0, 0));
        for (cols, rows) in [(0, 0), (1, 40), (90, LEAST_ROWS), (3, 3)] {
            let frame = scene.frame(30, cols, rows);
            assert_eq!(frame.rows.len(), usize::from(rows), "{}", scene.id);
            assert!(frame.rows.iter().all(|row| row.len() == usize::from(cols)));
        }
    }
}

#[test]
fn every_scene_can_be_picked_and_has_its_own_name() {
    let count = SCENES.len() as u64;
    let picked: BTreeSet<&str> = (0..count).map(|number| pick(u64::MAX - number).id).collect();
    assert_eq!(picked, BTreeSet::from(["chevron", "fighter", "hole", "world"]));
    let labels: BTreeSet<&str> = SCENES.iter().map(|scene| scene.label).collect();
    assert_eq!(labels.len(), SCENES.len());
}
