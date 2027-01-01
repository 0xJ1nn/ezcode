//! Exact palette token and tint arithmetic tests.

use ez_protocol::Look;
use ez_tui::theme::{Hue, Palette, look_label};
use ratatui::style::Color;

#[test]
fn ez_dark_tokens_match_design_exactly() {
    let p = Palette::for_look(Look::Void);
    assert_eq!(p.bg, Color::Rgb(0x05, 0x05, 0x05));
    assert_eq!(p.text, Color::Rgb(0xed, 0xed, 0xf0));
    assert_eq!(p.ink, Color::Rgb(0xff, 0xff, 0xff));
    assert_eq!(p.dim, Color::Rgb(0xa4, 0xa4, 0xae));
    assert_eq!(p.soft, Color::Rgb(0xb4, 0xb4, 0xbe));
    assert_eq!(p.line, Color::Rgb(0x78, 0x78, 0x82));
    assert_eq!(p.key, Color::Rgb(0xd0, 0xd0, 0xd8));
    assert_eq!(p.rule, Color::Rgb(0x3c, 0x3c, 0x46));
    assert_eq!(p.s1, Color::Rgb(0x0e, 0x0f, 0x14));
    assert_eq!(p.s2, Color::Rgb(0x16, 0x18, 0x22));
    assert_eq!(p.s3, Color::Rgb(0x23, 0x25, 0x30));
    assert_eq!(p.add, Color::Rgb(0x3d, 0xdc, 0x97));
    assert_eq!(p.del, Color::Rgb(0xff, 0x6b, 0x6b));
    assert_eq!(p.acc, Color::Rgb(0x5b, 0x8c, 0xff));
    assert_eq!(p.ok, Color::Rgb(0x3d, 0xdc, 0x97));
    assert_eq!(p.warn, Color::Rgb(0xff, 0xb5, 0x47));
    assert_eq!(p.err, Color::Rgb(0xff, 0x6b, 0x6b));
    assert_eq!(p.vio, Color::Rgb(0xa9, 0x8b, 0xff));
    assert_eq!(p.rose, Color::Rgb(0xff, 0x8f, 0xc7));
    assert_eq!(p.cyan, Color::Rgb(0x4f, 0xd8, 0xff));
    assert_eq!(p.mix, 13);
}

#[test]
fn ez_light_tokens_match_design_exactly() {
    let p = Palette::for_look(Look::Paper);
    assert_eq!(p.bg, Color::Rgb(0xff, 0xff, 0xff));
    assert_eq!(p.text, Color::Rgb(0x23, 0x23, 0x26));
    assert_eq!(p.ink, Color::Rgb(0x0a, 0x0a, 0x0a));
    assert_eq!(p.dim, Color::Rgb(0x52, 0x52, 0x5b));
    assert_eq!(p.soft, Color::Rgb(0x52, 0x52, 0x5b));
    assert_eq!(p.line, Color::Rgb(0x71, 0x71, 0x7a));
    assert_eq!(p.key, Color::Rgb(0x3a, 0x3a, 0x3f));
    assert_eq!(p.rule, Color::Rgb(0xc8, 0xca, 0xd0));
    assert_eq!(p.s1, Color::Rgb(0xf4, 0xf5, 0xf8));
    assert_eq!(p.s2, Color::Rgb(0xec, 0xee, 0xf4));
    assert_eq!(p.s3, Color::Rgb(0xd4, 0xd6, 0xde));
    assert_eq!(p.add, Color::Rgb(0x0e, 0x9f, 0x62));
    assert_eq!(p.del, Color::Rgb(0xd6, 0x3b, 0x3b));
    assert_eq!(p.acc, Color::Rgb(0x1f, 0x4f, 0xe6));
    assert_eq!(p.ok, Color::Rgb(0x0e, 0x9f, 0x62));
    assert_eq!(p.warn, Color::Rgb(0xb7, 0x6e, 0x00));
    assert_eq!(p.err, Color::Rgb(0xd6, 0x3b, 0x3b));
    assert_eq!(p.vio, Color::Rgb(0x6b, 0x4f, 0xe0));
    assert_eq!(p.rose, Color::Rgb(0xc9, 0x3f, 0x86));
    assert_eq!(p.cyan, Color::Rgb(0x0a, 0x8d, 0xb3));
    assert_eq!(p.mix, 9);
}

#[test]
fn computed_tints_and_edges_follow_the_mix_formula() {
    let void = Palette::for_look(Look::Void);
    // 13% acc #5B8CFF (91,140,255) into #050505 (5,5,5): red 91*.13 + 5*.87 = 16.18
    // rounds to 16; green 140*.13 + 5*.87 = 22.55 rounds to 23; blue 255*.13 + 5*.87 =
    // 37.5 rounds to 38, giving #101726.
    assert_eq!(void.tint(Hue::Acc), Color::Rgb(0x10, 0x17, 0x26));
    // 13 * 1.3 = 16.9% add #3DDC97 (61,220,151) into (5,5,5): red 14.464 rounds to
    // 14; green 41.335 rounds to 41; blue 29.674 rounds to 30, giving #0E291E.
    assert_eq!(void.tint(Hue::Add), Color::Rgb(0x0e, 0x29, 0x1e));
    // 13 * .45 = 5.85% cyan #4FD8FF (79,216,255) into (5,5,5): red 9.329 rounds to
    // 9; green 17.3435 rounds to 17; blue 19.625 rounds to 20, giving #091114.
    assert_eq!(void.faint(Hue::Cyan), Color::Rgb(0x09, 0x11, 0x14));
    // 55% err #FF6B6B (255,107,107) into (5,5,5): red 142.5 rounds to 143; green and
    // blue 61.1 round to 61, giving #8F3D3D.
    assert_eq!(void.edge(Hue::Err), Color::Rgb(0x8f, 0x3d, 0x3d));
    // 55% acc #5B8CFF (91,140,255) into (5,5,5): red 52.3 rounds to 52; green 79.25
    // rounds to 79; blue 142.5 rounds to 143, giving #344F8F.
    assert_eq!(void.edge(Hue::Acc), Color::Rgb(0x34, 0x4f, 0x8f));

    let paper = Palette::for_look(Look::Paper);
    // 9% acc #1F4FE6 (31,79,230) into #FFFFFF (255,255,255): red 234.84 rounds to 235;
    // green 239.16 rounds to 239; blue 252.75 rounds to 253, giving #EBEFFD.
    assert_eq!(paper.tint(Hue::Acc), Color::Rgb(0xeb, 0xef, 0xfd));
    // 55% acc (31,79,230) into (255,255,255): red 131.8 rounds to 132; green 158.2
    // rounds to 158; blue 241.25 rounds to 241, giving #849EF1.
    assert_eq!(paper.edge(Hue::Acc), Color::Rgb(0x84, 0x9e, 0xf1));
}

#[test]
fn mono_and_term16_use_flat_tints() {
    let mono = Palette::for_look(Look::Mono);
    assert_eq!(mono.tint(Hue::Acc), mono.s1);
    assert_eq!(mono.tint(Hue::Add), mono.bg);
    assert_eq!(mono.tint(Hue::Del), mono.bg);
    assert_eq!(mono.faint(Hue::Cyan), mono.bg);
    assert_eq!(mono.edge(Hue::Acc), Color::Rgb(0x34, 0x4f, 0x8f));

    let term = Palette::for_look(Look::Term16);
    assert_eq!(term.tint(Hue::Acc), Color::Black);
    assert_eq!(term.faint(Hue::Cyan), Color::Black);
    assert_eq!(term.edge(Hue::Acc), Color::Blue);
    assert_eq!(term.edge(Hue::Err), Color::Red);
}

#[test]
fn look_labels_use_the_brand_names() {
    assert_eq!(look_label(Look::Void), "ez dark");
    assert_eq!(look_label(Look::Paper), "ez light");
    assert_eq!(look_label(Look::Mono), "ez mono");
    assert_eq!(look_label(Look::Term16), "16 colours");
}
