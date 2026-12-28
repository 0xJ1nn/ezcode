use super::{Mounts, for_command, for_server, own_folder};
use crate::Fence;
use std::path::{Path, PathBuf};

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let place = std::env::temp_dir().join(format!("ez-mounts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&place);
        for (file, text) in [
            ("project/.git/config", "[core]"),
            ("project/.git/hooks/sample", ""),
            ("project/.env", "KEY=secret"),
            ("project/.env.example", "KEY="),
            ("project/keys/live.txt", "secret"),
            ("project/src/main.rs", ""),
            ("project/.idea/keys/live.txt", "secret"),
            ("home/.ssh/id_test", "secret"),
            ("home/.claude/token", "secret"),
            ("home/.claude/skills/a/run.sh", ""),
            ("home/.netrc", "secret"),
            ("cache/sandbox/x", ""),
        ] {
            let file = place.join(file);
            assert!(file.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok()));
            assert!(std::fs::write(file, text).is_ok());
        }
        Self(place.canonicalize().unwrap_or(place))
    }

    fn fence(&self) -> Fence {
        Fence {
            root: self.0.join("project"),
            home: self.0.join("home"),
            readable: vec![self.0.join("home/.claude/skills")],
            temporary: Vec::new(),
            secrets: vec![".env".to_owned(), ".env.*".to_owned()],
            copies: vec![".env*.example".to_owned()],
            allowed: Vec::new(),
            denied: vec!["keys/*".to_owned(), ".idea/keys/*".to_owned()],
            proxy: None,
        }
    }

    fn mounts(&self, work_out: impl Fn(&Fence, &Path, &Path) -> std::io::Result<Mounts>) -> Option<Mounts> {
        let cache = self.0.join("cache/sandbox");
        let made = own_folder(&cache).and_then(|own| work_out(&self.fence(), &cache, &own));
        assert!(made.is_ok(), "{:?}", made.err());
        made.ok()
    }
}

impl Place {
    /// What lies at the top of the project and of its repository.
    fn names(&self) -> Vec<PathBuf> {
        let folders = ["project", "project/.git"].map(|name| std::fs::read_dir(self.0.join(name)));
        let mut names: Vec<_> = folders
            .into_iter()
            .flatten()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Where the mounts say this about a path, from the first argument on. The last such place counts.
fn at(mounts: &Mounts, how: &str, path: &Path) -> Option<usize> {
    let args = &mounts.args;
    (0..args.len()).rev().find(|start| {
        let end = start + if how == "--tmpfs" { 1 } else { 2 };
        args[*start] == how && args.get(end).is_some_and(|last| last == path)
    })
}

#[test]
fn closed_places_lie_on_top_of_open_ones() {
    let place = Place::new("order");
    let Some(mounts) = place.mounts(for_command) else {
        return;
    };
    let path = |name: &str| place.0.join(name);
    let open = at(&mounts, "--bind", &path("project"));
    assert!(open.is_some());
    for fixed in [".git/config", ".git/hooks", ".git/modules", ".git/commondir", ".vscode"] {
        assert!(at(&mounts, "--ro-bind", &path("project").join(fixed)) > open, "{fixed}");
    }
    let held = at(&mounts, "--bind", &path("project/.idea"));
    assert!(held.is_some() && at(&mounts, "--ro-bind", &path("project/.idea")) > held);
    let git = at(&mounts, "--bind", &path("project/.git"));
    assert!(git > open && git < at(&mounts, "--ro-bind", &path("project/.git/config")));
    for secret in ["project/.env", "project/keys/live.txt", "home/.netrc"] {
        let shut = at(&mounts, "--ro-bind", &path(secret));
        assert!(
            shut.is_some_and(|at| mounts.args[at + 1] == path("cache/fence/shut")),
            "{secret}"
        );
    }
    assert!(
        at(&mounts, "--bind", &path("project/keys")).is_some(),
        "it keeps its name"
    );
    assert_eq!(at(&mounts, "--ro-bind", &path("project/.env.example")), None);
    let emptied = at(&mounts, "--tmpfs", &path("home/.claude"));
    assert!(emptied.is_some() && emptied < at(&mounts, "--ro-bind", &path("home/.claude/skills")));
    assert!(at(&mounts, "--tmpfs", &path("home/.ssh")).is_some());
}

#[test]
fn a_server_changes_only_the_folders_of_a_project_and_leaves_nothing_there() {
    let place = Place::new("server");
    let path = |name: &str| place.0.join(name);
    let before = place.names();
    let Some(mounts) = place.mounts(for_server) else { return };
    assert_eq!(place.names(), before);
    let top = at(&mounts, "--ro-bind", &path("project"));
    assert!(top.is_some() && at(&mounts, "--bind", &path("project")).is_none());
    assert!(at(&mounts, "--bind", &path("project/src")) > top);
    for fixed in ["project/.git", "project/.idea"] {
        let open = at(&mounts, "--bind", &path(fixed));
        assert!(at(&mounts, "--ro-bind", &path(fixed)) > open, "{fixed}");
    }
    for secret in ["project/.env", "project/keys/live.txt", "project/.idea/keys/live.txt"] {
        let shut = at(&mounts, "--ro-bind", &path(secret));
        assert!(
            shut.is_some_and(|at| mounts.args[at + 1] == path("cache/fence/shut")),
            "{secret}"
        );
    }
}

#[test]
fn nothing_made_for_the_command_stays_behind() {
    let place = Place::new("behind");
    let before = place.names();
    let mounts = place.mounts(for_command);
    assert!(place.names().len() > before.len());
    assert!(
        !place.0.join("project/.bashrc").exists(),
        "nothing runs it in a project"
    );
    drop(mounts);
    assert_eq!(place.names(), before);
}
