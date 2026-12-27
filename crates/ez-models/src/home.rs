//! The user's home and XDG folders, with Windows fallbacks.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

fn variable(get: &impl Fn(&str) -> Option<OsString>, name: &str) -> Option<PathBuf> {
    get(name).filter(|value| !value.is_empty()).map(PathBuf::from)
}

fn home_in(get: &impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(home) = variable(get, "HOME") {
        return Some(home);
    }
    if let Some(home) = variable(get, "USERPROFILE") {
        return Some(home);
    }
    let mut drive = get("HOMEDRIVE").filter(|value| !value.is_empty())?;
    let path = get("HOMEPATH").filter(|value| !value.is_empty())?;
    drive.push(path);
    Some(PathBuf::from(drive))
}

fn dir_in(get: &impl Fn(&str) -> Option<OsString>, xdg: &str, fallback: &str) -> Option<PathBuf> {
    variable(get, xdg).or_else(|| home_in(get).map(|home| home.join(fallback)))
}

/// The user's home folder: `HOME`, then `USERPROFILE`, then `HOMEDRIVE` and `HOMEPATH`.
pub fn home() -> Option<PathBuf> {
    home_in(&|name| env::var_os(name))
}

/// The folder for settings and instructions: `XDG_CONFIG_HOME` or `<home>/.config`.
pub fn config_dir() -> Option<PathBuf> {
    dir_in(&|name| env::var_os(name), "XDG_CONFIG_HOME", ".config")
}

/// The folder for cached lists: `XDG_CACHE_HOME` or `<home>/.cache`.
pub fn cache_dir() -> Option<PathBuf> {
    dir_in(&|name| env::var_os(name), "XDG_CACHE_HOME", ".cache")
}

/// The folder for state and sessions: `XDG_STATE_HOME` or `<home>/.local/state`.
pub fn state_dir() -> Option<PathBuf> {
    dir_in(&|name| env::var_os(name), "XDG_STATE_HOME", ".local/state")
}

/// The folder for user data such as the usage log: `XDG_DATA_HOME` or `<home>/.local/share`.
pub fn data_dir() -> Option<PathBuf> {
    dir_in(&|name| env::var_os(name), "XDG_DATA_HOME", ".local/share")
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;

    use super::{dir_in, home_in};

    fn lookup<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    }

    #[test]
    fn home_prefers_home_then_profile_then_drive() {
        let both = [("HOME", "/home/me"), ("USERPROFILE", r"C:\Users\name\profile")];
        assert_eq!(home_in(&lookup(&both)), Some(PathBuf::from("/home/me")));
        let profile = [("HOME", ""), ("USERPROFILE", r"C:\Users\name\profile")];
        assert_eq!(
            home_in(&lookup(&profile)),
            Some(PathBuf::from(r"C:\Users\name\profile"))
        );
        let drive = [("HOMEDRIVE", "C:"), ("HOMEPATH", r"\Users\name\profile")];
        let mut expected = OsString::from("C:");
        expected.push(r"\Users\name\profile");
        assert_eq!(home_in(&lookup(&drive)), Some(PathBuf::from(expected)));
        assert_eq!(home_in(&lookup(&[])), None);
    }

    #[test]
    fn xdg_folders_override_the_home_fallback() {
        let set = [
            ("HOME", "/home/me"),
            ("XDG_CONFIG_HOME", "/cfg"),
            ("XDG_STATE_HOME", ""),
        ];
        let config = |vars: &[(&str, &str)]| dir_in(&lookup(vars), "XDG_CONFIG_HOME", ".config");
        let state = |vars: &[(&str, &str)]| dir_in(&lookup(vars), "XDG_STATE_HOME", ".local/state");
        assert_eq!(config(&set), Some(PathBuf::from("/cfg")));
        let fallback = PathBuf::from("/home/me").join(".local/state");
        assert_eq!(config(&set[..2]), Some(PathBuf::from("/cfg")));
        assert_eq!(state(&set), Some(fallback));
        assert_eq!(dir_in(&lookup(&[]), "XDG_CACHE_HOME", ".cache"), None);
    }
}
