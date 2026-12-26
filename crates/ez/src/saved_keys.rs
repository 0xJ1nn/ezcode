//! The names of the providers whose key ez has put in the keychain. Opening the keychain can ask the user for a
//! password, so who has a key there is written down beside the sessions. The keys themselves never are.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Result, Write};
use std::path::PathBuf;

use ez_core::session_log::default_sessions_dir;

fn path() -> Option<PathBuf> {
    Some(default_sessions_dir()?.parent()?.join("saved-keys"))
}

/// The providers with a saved key, as far as this computer knows.
pub(crate) fn saved_keys() -> BTreeSet<String> {
    let text = path().and_then(|path| std::fs::read_to_string(path).ok());
    text.iter().flat_map(|text| text.lines()).map(str::to_owned).collect()
}

/// Notes that the key of this provider is in the keychain.
pub(crate) fn remember_key(provider: &str) -> Result<()> {
    let Some(path) = path().filter(|_| !saved_keys().contains(provider)) else {
        return Ok(());
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // One write at the end of the file, so two windows cannot lose each other's line.
    File::options()
        .append(true)
        .create(true)
        .open(path)?
        .write_all(format!("{provider}\n").as_bytes())
}
