//! Golden frame comparisons and render-budget checks for `ez-motion`.

use ez_motion::{Tone, find, loaders};
use std::time::Instant;

fn read_frame_fixture(name: &str) -> String {
    let path = format!("{}/tests/frames/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path);
    assert!(text.is_ok(), "missing fixture {path}: {text:?}");
    text.unwrap_or_default().trim_end_matches('\n').to_owned()
}

#[test]
fn d3_loaders_match_exported_frames_and_tones() {
    for id in ["torus", "raised", "scan", "crew", "links"] {
        let Some(loader) = find(id) else {
            assert!(find(id).is_some(), "missing loader {id}");
            return;
        };
        for t in [0_u64, 250, 1000] {
            let frame = (loader.frame)(t, 32, 13);
            let expected_plain = read_frame_fixture(&format!("{id}_{t}.txt"));
            assert_eq!(frame.to_plain_text(), expected_plain, "{id} at t={t}");

            let expected_tagged = read_frame_fixture(&format!("{id}_{t}.tone"));
            let actual_tagged: String = frame
                .to_plain_text()
                .lines()
                .zip(frame.to_tone_text().lines())
                .flat_map(|(chars, tones)| [chars, tones])
                .collect::<Vec<_>>()
                .join("\n");
            assert_eq!(actual_tagged, expected_tagged, "{id} tones at t={t}");
        }
    }
}

#[test]
fn the_raised_cube_matches_its_design_at_the_size_home_gives_it() {
    let frame = loaders::raised::frame(0, 80, 30);
    assert_eq!(frame.to_plain_text(), read_frame_fixture("raised_large.txt"));
    let tones = read_frame_fixture("raised_large.tone");
    let expected: Vec<&str> = tones.lines().skip(1).step_by(2).collect();
    assert_eq!(frame.to_tone_text(), expected.join("\n"));
}

#[test]
fn braille_and_bar_match_exported_frames() {
    for t in [0_u64, 250, 1000] {
        let expected_braille = read_frame_fixture(&format!("braille_{t}.txt"));
        let mut lines = expected_braille.lines();
        let glyph = lines.next().unwrap_or_default();
        let label = lines.next().unwrap_or_default();
        let frame = loaders::braille::frame(t, 16, 2);
        assert_eq!(frame.rows[0][0].ch.to_string(), glyph, "braille glyph t={t}");
        assert_eq!(frame.rows[0][0].tone, Tone::Accent);
        let row1: String = frame.rows[1].iter().map(|c| c.ch).collect();
        assert_eq!(row1.trim_end(), label, "braille label t={t}");

        let expected_bar = read_frame_fixture(&format!("bar_{t}.txt"));
        let bar_frame = loaders::bar::frame(t, 32, 3);
        let actual_lines: Vec<String> = bar_frame
            .to_plain_text()
            .lines()
            .map(|line| line.trim_end().to_owned())
            .collect();
        let expected_lines: Vec<String> = expected_bar.lines().map(|line| line.trim_end().to_owned()).collect();
        assert_eq!(actual_lines, expected_lines, "bar at t={t}");
    }
}

#[test]
fn decode_is_deterministic_for_a_given_timestamp() {
    let first = loaders::decode::frame(500, 32, 10);
    let second = loaders::decode::frame(500, 32, 10);
    assert_eq!(first, second);
    let settled = loaders::decode::frame(2000, 32, 10);
    assert!(settled.to_plain_text().contains("plan ready"));
}

#[test]
fn torus_and_crew_render_within_two_milliseconds_at_80x24() {
    let budget_ms = if cfg!(debug_assertions) { 50.0 } else { 2.0 };
    for id in ["torus", "crew"] {
        let Some(loader) = find(id) else {
            assert!(find(id).is_some(), "missing loader {id}");
            return;
        };
        let _warmup = (loader.frame)(0, 80, 24);
        let start = Instant::now();
        let runs = 20_u32;
        for step in 0..runs {
            let _frame = (loader.frame)(u64::from(step) * 50, 80, 24);
        }
        let avg_ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(runs);
        assert!(
            avg_ms < budget_ms,
            "{id} averaged {avg_ms:.3} ms at 80x24 (budget {budget_ms} ms)"
        );
    }
}
