//! The name the binary runs under, its help text and the working folder flag.

use std::path::Path;

use anyhow::{Context, bail};

/// The program name: `ezcode` when started through that name, otherwise `ez`.
pub(crate) fn name() -> &'static str {
    let Some(arg0) = std::env::args_os().next() else {
        return "ez";
    };
    let stem = Path::new(&arg0).file_stem().and_then(|stem| stem.to_str());
    if stem == Some("ezcode") { "ezcode" } else { "ez" }
}

/// Help text with the program name it was started as.
pub(crate) fn help(text: &str) -> String {
    if name() == "ez" {
        text.to_owned()
    } else {
        text.replace("ez ", "ezcode ")
    }
}

/// An argument error with `ez` hints renamed for `ezcode`.
pub(crate) fn message(text: &str) -> String {
    if name() == "ez" {
        text.to_owned()
    } else {
        text.replace("`ez ", "`ezcode ")
    }
}

/// Enters the working folder given with `-C` or `--cwd`.
pub(crate) fn enter_cwd(path: Option<&Path>) -> anyhow::Result<()> {
    let Some(path) = path else {
        return Ok(());
    };
    let dir = path
        .canonicalize()
        .with_context(|| format!("cannot enter folder {}: it does not exist", path.display()))?;
    if !dir.is_dir() {
        bail!("cannot enter folder {}: it is not a folder", path.display());
    }
    std::env::set_current_dir(&dir).with_context(|| format!("cannot enter folder {}", path.display()))?;
    Ok(())
}
