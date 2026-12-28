//! Known language servers, user config merging, and executable lookup.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ez_protocol::{Environment, LanguageServer, Lsp};
use serde_json::Value;

/// One resolved language server configuration ready to be looked up and started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerSpec {
    /// Display and config name of the server.
    pub(crate) name: String,
    /// Program name or absolute path.
    pub(crate) command: String,
    /// Arguments passed to the program.
    pub(crate) args: Vec<String>,
    /// Extra environment variables from config.
    pub(crate) env: BTreeMap<String, String>,
    /// File extension (without leading `.`) to LSP language identifier.
    pub(crate) extensions: BTreeMap<String, String>,
    /// Initialization options and `workspace/configuration` source.
    pub(crate) options: Option<Value>,
    /// Seconds to wait for a change to settle, or `None` for no limit.
    pub(crate) wait: Option<u64>,
    /// True when the user named this server in config (missing binary is reported once).
    pub(crate) named_by_user: bool,
}

impl ServerSpec {
    /// Returns the LSP language identifier for `path` if this server handles its extension.
    pub(crate) fn language_for(&self, path: &Path) -> Option<&str> {
        let ext = path.extension()?.to_str()?;
        self.extensions.get(ext).map(String::as_str)
    }
}

/// Resolves the servers active for `lsp`, reporting incomplete custom entries through `tell`.
pub(crate) fn resolve_servers(lsp: &Lsp, tell: &(dyn Fn(String) + Send + Sync)) -> Vec<ServerSpec> {
    let entries = match lsp {
        Lsp::Known(false) => return Vec::new(),
        Lsp::Known(true) => return known_servers(),
        Lsp::Named(entries) => entries,
    };

    let mut by_name: BTreeMap<String, ServerSpec> = known_servers()
        .into_iter()
        .map(|spec| (spec.name.clone(), spec))
        .collect();

    for (name, entry) in entries {
        if entry.disabled {
            by_name.remove(name);
            continue;
        }
        if let Some(existing) = by_name.get_mut(name) {
            apply_override(existing, entry);
            continue;
        }
        match build_custom(name, entry) {
            Some(spec) => {
                by_name.insert(name.clone(), spec);
            }
            None => tell(format!("{name} needs both command and extensions; leaving it out")),
        }
    }

    let mut servers: Vec<ServerSpec> = by_name.into_values().collect();
    // User-named servers take priority when extensions overlap.
    servers.sort_by_key(|spec| (!spec.named_by_user, spec.name.clone()));
    servers
}

fn apply_override(target: &mut ServerSpec, entry: &LanguageServer) {
    target.named_by_user = true;
    if let Some(command) = &entry.command {
        target.command = command.clone();
    }
    if let Some(args) = &entry.args {
        target.args = args.clone();
    }
    if let Some(extensions) = &entry.extensions {
        target.extensions = normalize_extensions(extensions);
    }
    if let Some(options) = &entry.options {
        target.options = Some(options.clone());
    }
    target.env = entry.env.clone();
    target.wait = entry.wait;
}

fn build_custom(name: &str, entry: &LanguageServer) -> Option<ServerSpec> {
    let command = entry.command.as_ref()?.trim();
    if command.is_empty() {
        return None;
    }
    let extensions = entry.extensions.as_ref()?;
    let normalized = normalize_extensions(extensions);
    if normalized.is_empty() {
        return None;
    }
    Some(ServerSpec {
        name: name.to_owned(),
        command: command.to_owned(),
        args: entry.args.clone().unwrap_or_default(),
        env: entry.env.clone(),
        extensions: normalized,
        options: entry.options.clone(),
        wait: entry.wait,
        named_by_user: true,
    })
}

fn normalize_extensions(extensions: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    extensions
        .iter()
        .filter_map(|(ext, lang)| {
            let trimmed = ext.strip_prefix('.').unwrap_or(ext);
            if trimmed.is_empty() || lang.is_empty() {
                return None;
            }
            Some((trimmed.to_owned(), lang.clone()))
        })
        .collect()
}

fn known_servers() -> Vec<ServerSpec> {
    vec![
        known("rust", "rust-analyzer", &[], &[("rs", "rust")]),
        known("go", "gopls", &[], &[("go", "go")]),
        known(
            "c",
            "clangd",
            &[],
            &[
                ("c", "c"),
                ("h", "c"),
                ("cc", "cpp"),
                ("cpp", "cpp"),
                ("cxx", "cpp"),
                ("hpp", "cpp"),
                ("hh", "cpp"),
            ],
        ),
        known(
            "typescript",
            "typescript-language-server",
            &["--stdio"],
            &[
                ("ts", "typescript"),
                ("mts", "typescript"),
                ("cts", "typescript"),
                ("tsx", "typescriptreact"),
                ("js", "javascript"),
                ("mjs", "javascript"),
                ("cjs", "javascript"),
                ("jsx", "javascriptreact"),
            ],
        ),
        known(
            "python",
            "pyright-langserver",
            &["--stdio"],
            &[("py", "python"), ("pyi", "python")],
        ),
        known("swift", "sourcekit-lsp", &[], &[("swift", "swift")]),
        known("zig", "zls", &[], &[("zig", "zig")]),
    ]
}

fn known(name: &str, command: &str, args: &[&str], extensions: &[(&str, &str)]) -> ServerSpec {
    ServerSpec {
        name: name.to_owned(),
        command: command.to_owned(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        env: BTreeMap::new(),
        extensions: extensions
            .iter()
            .map(|(ext, lang)| ((*ext).to_owned(), (*lang).to_owned()))
            .collect(),
        options: None,
        wait: LanguageServer::default().wait,
        named_by_user: false,
    }
}

/// Finds `program` in absolute directories of `PATH` from `env`, never searching the project folder.
pub(crate) fn find_program(program: &str, env: &Environment) -> Option<PathBuf> {
    if program.is_empty() {
        return None;
    }
    if program.chars().any(std::path::is_separator) {
        let path = Path::new(program);
        if !path.is_absolute() {
            return None;
        }
        return find_candidate(path, env);
    }
    let path_var = path_env_value(env, "PATH")?;
    for dir in std::env::split_paths(path_var) {
        if !dir.is_absolute() {
            continue;
        }
        if let Some(found) = find_candidate(&dir.join(program), env) {
            return Some(found);
        }
    }
    None
}

fn find_candidate(base: &Path, env: &Environment) -> Option<PathBuf> {
    if is_executable(base) {
        return Some(base.to_path_buf());
    }
    #[cfg(windows)]
    {
        let pathext = path_env_value(env, "PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD");
        let name = base.file_name()?.to_string_lossy();
        let parent = base.parent()?;
        for ext in pathext.split(';') {
            if ext.is_empty() {
                continue;
            }
            let candidate = parent.join(format!("{name}{ext}"));
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    let _ = env;
    None
}

fn path_env_value<'a>(env: &'a Environment, name: &str) -> Option<&'a str> {
    if cfg!(windows) {
        env.iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    } else {
        env.get(name)
    }
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn false_gives_none_and_true_gives_all_known() {
        let noop = |_: String| {};
        assert!(resolve_servers(&Lsp::Known(false), &noop).is_empty());
        let known = resolve_servers(&Lsp::Known(true), &noop);
        let names: Vec<&str> = known.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names.len(), 7);
        for name in ["rust", "go", "c", "typescript", "python", "swift", "zig"] {
            assert!(names.contains(&name), "missing {name}");
        }
        assert!(known.iter().all(|s| !s.named_by_user && s.wait == Some(10)));
    }

    #[test]
    fn overrides_merge_and_unknown_without_fields_is_reported() {
        let messages = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&messages);
        let tell = move |msg: String| {
            if let Ok(mut list) = recorded.lock() {
                list.push(msg);
            }
        };
        let mut map = BTreeMap::new();
        map.insert(
            "rust".to_owned(),
            LanguageServer {
                args: Some(vec!["--verbose".to_owned()]),
                env: BTreeMap::from([("FOO".to_owned(), "1".to_owned())]),
                wait: None,
                ..LanguageServer::default()
            },
        );
        map.insert(
            "go".to_owned(),
            LanguageServer {
                disabled: true,
                ..LanguageServer::default()
            },
        );
        map.insert(
            "bad".to_owned(),
            LanguageServer {
                command: Some("bad-lsp".to_owned()),
                ..LanguageServer::default()
            },
        );
        map.insert(
            "custom".to_owned(),
            LanguageServer {
                command: Some("custom-lsp".to_owned()),
                extensions: Some(BTreeMap::from([(".foo".to_owned(), "foo".to_owned())])),
                wait: Some(3),
                ..LanguageServer::default()
            },
        );

        let servers = resolve_servers(&Lsp::Named(map), &tell);
        assert!(servers.iter().all(|s| s.name != "go" && s.name != "bad"));
        let rust = servers.iter().find(|s| s.name == "rust");
        assert_eq!(rust.map(|s| s.command.as_str()), Some("rust-analyzer"));
        assert_eq!(
            rust.map(|s| s.args.as_slice()),
            Some(["--verbose".to_owned()].as_slice())
        );
        assert_eq!(rust.and_then(|s| s.wait), None);
        assert_eq!(rust.map(|s| s.named_by_user), Some(true));
        assert_eq!(rust.and_then(|s| s.env.get("FOO").map(String::as_str)), Some("1"));

        let custom = servers.iter().find(|s| s.name == "custom");
        assert_eq!(
            custom.and_then(|s| s.extensions.get("foo").map(String::as_str)),
            Some("foo")
        );

        let told = messages.lock().map(|list| list.clone()).unwrap_or_default();
        assert_eq!(told.len(), 1);
        assert!(told[0].contains("bad"));
    }

    #[test]
    fn find_program_refuses_relative_paths_and_relative_path_entries() {
        let env = Environment::from(vec![("PATH".to_owned(), "./bin:relative".to_owned())]);
        assert_eq!(find_program("./rust-analyzer", &env), None);
        assert_eq!(find_program("nonexistent-ez-lsp-bin", &env), None);
    }

    #[cfg(unix)]
    #[test]
    fn find_program_finds_executable_in_absolute_path() -> Result<(), Box<dyn std::error::Error>> {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ez-lsp-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let bin = dir.join("fake-lsp");
        std::fs::write(&bin, b"#!/bin/sh\n")?;
        let mut perms = std::fs::metadata(&bin)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&bin, perms)?;

        let env = Environment::from(vec![("PATH".to_owned(), dir.to_string_lossy().into_owned())]);
        assert_eq!(find_program("fake-lsp", &env), Some(bin.clone()));
        assert_eq!(find_program(&bin.to_string_lossy(), &env), Some(bin));

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
