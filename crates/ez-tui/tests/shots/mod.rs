//! Compares whole screens with the files in `snapshots`.

use ez_tui::store::AppState;

use crate::frame::rows;

/// Renders the state at a size and compares it with `snapshots/{name}_{width}x{height}_void.txt`.
pub fn snapshot_screen(name: &str, state: &mut AppState, width: u16, height: u16) {
    let mut text = rows(state, width, height).join("\n");
    text.push('\n');
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/snapshots");
    let path = format!("{folder}/{name}_{width}x{height}_void.txt");
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        let _ = std::fs::write(&path, &text);
    }
    assert_eq!(text, std::fs::read_to_string(&path).unwrap_or_default(), "{name}");
}
