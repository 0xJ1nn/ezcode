//! Which places on a computer a fenced command can write to, and which it cannot read.

use std::path::{Path, PathBuf};

/// Files and folders in the home folder that hold keys, tokens, or what other programs know about the user.
const KEYS: [&str; 24] = [
    ".ssh",
    ".aws",
    ".azure",
    ".gnupg",
    ".kube",
    ".netrc",
    ".okta",
    ".vault-token",
    ".docker/config.json",
    ".git-credentials",
    ".terraform.d/credentials.tfrc.json",
    ".claude",
    ".codex",
    ".gemini",
    ".hermes",
    ".config/gcloud",
    ".config/gh",
    ".local/share/opencode/auth.json",
    ".local/state/ezcode",
    "Library/Keychains",
    "Library/Cookies",
    "Library/Application Support/Google/Chrome",
    "Library/Application Support/Firefox",
    "Library/Application Support/BraveSoftware",
];

/// The places with keys that exist below the user's home folder.
pub(crate) fn keys(home: &Path) -> Vec<PathBuf> {
    let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let found = KEYS.iter().map(|key| home.join(key)).filter(|place| place.exists());
    found.collect()
}

/// The cache only fenced commands use. It is made when it is not there yet.
pub(crate) fn own_cache(home: &Path) -> Option<PathBuf> {
    let cache = cache(home);
    std::fs::create_dir_all(&cache).ok()?;
    cache.canonicalize().ok()
}

fn cache(home: &Path) -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from);
    base.unwrap_or_else(|| home.join(".cache")).join("ezcode/sandbox")
}

/// The folders git keeps this project's history in when they lie outside of it, as in a worktree.
pub(crate) fn git_folders(root: &Path) -> Vec<PathBuf> {
    let read = |file: PathBuf| std::fs::read_to_string(file).ok();
    let Some(pointer) = read(root.join(".git")) else {
        return Vec::new();
    };
    let Some(place) = pointer.trim().strip_prefix("gitdir: ") else {
        return Vec::new();
    };
    let Ok(own) = root.join(place).canonicalize() else {
        return Vec::new();
    };
    // Only a worktree git itself registered points back here. Any other pointer came with the project.
    let points_back = read(own.join("gitdir")).and_then(|back| Path::new(back.trim()).canonicalize().ok());
    if points_back != root.join(".git").canonicalize().ok() {
        return Vec::new();
    }
    let shared = read(own.join("commondir")).and_then(|shared| own.join(shared.trim()).canonicalize().ok());
    std::iter::once(own).chain(shared).collect()
}

/// Variables that lead tools to the sandbox's own caches, and to the network when there is a way to it.
pub(crate) fn environment(home: &Path, proxy: Option<u16>) -> Vec<(String, String)> {
    let mut env = vec![("EZ_SANDBOX".to_owned(), "1".to_owned())];
    let cache = cache(home);
    for (name, folder) in [
        ("npm_config_cache", "npm"),
        ("GOCACHE", "go"),
        ("XDG_CACHE_HOME", "xdg"),
    ] {
        env.push((name.to_owned(), cache.join(folder).display().to_string()));
    }
    if let Some(port) = proxy {
        let address = format!("http://127.0.0.1:{port}");
        for name in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
        ] {
            env.push((name.to_owned(), address.clone()));
        }
        for name in ["NO_PROXY", "no_proxy"] {
            env.push((name.to_owned(), "localhost,127.0.0.1,::1".to_owned()));
        }
        // Node reads the proxy variables only when told to.
        env.push(("NODE_USE_ENV_PROXY".to_owned(), "1".to_owned()));
    }
    env
}

/// A pattern of a rule as a regular expression for the rest of a path below the project.
pub(crate) fn pattern(rule: &str) -> String {
    rule.split('*').map(escaped).collect::<Vec<_>>().join(".*")
}

/// Text that a regular expression matches as it is.
pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if !ch.is_alphanumeric() && !matches!(ch, '/' | '_' | '-' | ' ') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{escaped, pattern};

    #[test]
    fn a_rule_becomes_a_pattern_that_means_the_same() {
        assert_eq!(pattern("keys/*.txt"), r"keys/.*\.txt");
        assert_eq!(escaped("/a b/c(1).d"), r"/a b/c\(1\)\.d");
    }
}
