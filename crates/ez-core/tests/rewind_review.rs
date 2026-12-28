//! Symlink aliases, read errors and partial put-backs cannot lose a snapshot.

use std::path::PathBuf;

use ez_core::CheckpointStore;
#[cfg(unix)]
use ez_core::ToolExecutor;
#[cfg(unix)]
use serde_json::json;

struct Place(PathBuf);

impl Place {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ez-rewind-review-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        assert!(std::fs::create_dir_all(path.join("project/src")).is_ok());
        assert!(std::fs::create_dir_all(path.join("outside")).is_ok());
        assert!(std::fs::write(path.join("project/src/a.txt"), "one").is_ok());
        assert!(std::fs::write(path.join("project/src/b.txt"), "two").is_ok());
        assert!(std::fs::write(path.join("outside/a.txt"), "elsewhere").is_ok());
        // On a Mac the folder for temporary files is behind a link.
        Self(path.canonicalize().unwrap_or(path))
    }

    fn root(&self) -> PathBuf {
        self.0.join("project")
    }

    fn files(&self) -> PathBuf {
        self.0.join("files")
    }

    #[cfg(unix)]
    fn file(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.root().join(name)).ok()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
fn mode(bits: u32) -> std::fs::Permissions {
    use std::os::unix::fs::PermissionsExt;
    std::fs::Permissions::from_mode(bits)
}

#[cfg(unix)]
#[test]
fn a_symlink_and_its_target_in_one_turn_keep_one_snapshot() {
    let place = Place::new("alias");
    let root = place.root();
    let link = root.join("link.txt");
    let real = root.join("src/a.txt");
    assert!(std::os::unix::fs::symlink(&real, &link).is_ok());

    let store = CheckpointStore::open(place.files());
    store.begin_turn("m-1", "one");
    store.record_before(&link);
    assert!(std::fs::write(&link, "written").is_ok());
    store.record_after(&link);
    store.record_before(&real);
    assert!(std::fs::write(&real, "second").is_ok());
    store.record_after(&real);

    let changes = store.changes_since(0);
    assert_eq!(changes.len(), 1, "one file has one snapshot");
    assert_eq!(changes[0].path, real);
    assert_eq!(changes[0].before.as_deref(), Some(b"one".as_slice()));
    assert_eq!(changes[0].after.as_deref(), Some(b"second".as_slice()));
    assert_eq!(store.rewind(0).restored, [real]);
    assert_eq!(place.file("src/a.txt").as_deref(), Some("one"));
    assert_eq!(place.file("link.txt").as_deref(), Some("one"));
}

#[cfg(unix)]
#[test]
fn a_link_stands_for_its_target_wherever_that_is() {
    let place = Place::new("dangling");
    let root = place.root();
    let targets = [
        root.join("src/missing.txt"),
        root.join("top.txt"),
        place.0.join("outside/a.txt"),
        place.0.join("outside/missing.txt"),
    ];
    let links: Vec<PathBuf> = (0..4).map(|n| root.join(format!("src/link-{n}"))).collect();
    let written = [
        "missing.txt",
        "../top.txt",
        "../../outside/a.txt",
        "../../outside/missing.txt",
    ];
    for (link, target) in links.iter().zip(written) {
        assert!(std::os::unix::fs::symlink(target, link).is_ok());
    }

    let store = CheckpointStore::default();
    store.begin_turn("m-1", "one");
    for link in &links {
        store.record_before(link);
        assert!(std::fs::write(link, "written").is_ok());
        store.record_after(link);
    }
    let outcome = store.rewind(0);
    assert!(outcome.kept.is_empty() && outcome.failed.is_empty(), "{outcome:?}");
    assert_eq!(outcome.restored.len(), 4);
    for (link, target) in links.iter().zip(&targets) {
        assert!(outcome.restored.contains(target), "{outcome:?}");
        assert!(link.is_symlink(), "the link stays");
    }
    let found = targets.map(|target| std::fs::read_to_string(target).ok());
    assert_eq!(found, [None, None, Some("elsewhere".to_owned()), None]);
}

#[test]
fn a_write_that_failed_on_a_folder_does_not_stop_a_rewind() {
    let place = Place::new("folder");
    let folder = place.root().join("src");
    let later = place.root().join("later");
    let store = CheckpointStore::open(place.files());
    store.begin_turn("m-1", "one");
    for path in [&folder, &later] {
        store.record_before(path);
        store.record_after(path);
    }
    assert!(std::fs::create_dir(&later).is_ok());
    let outcome = store.rewind(0);
    assert!(outcome.failed.is_empty() && outcome.kept.is_empty(), "{outcome:?}");
    assert!(store.turns().is_empty());
    assert!(folder.is_dir() && later.is_dir());
}

#[cfg(unix)]
#[test]
fn a_directory_in_place_of_a_created_file_is_not_absence() {
    let place = Place::new("created-dir");
    let created = place.root().join("src/created.txt");
    let store = CheckpointStore::open(place.files());
    store.begin_turn("m-1", "one");
    store.record_before(&created);
    assert!(std::fs::write(&created, "new").is_ok());
    store.record_after(&created);

    assert!(std::fs::remove_file(&created).is_ok());
    assert!(std::fs::create_dir(&created).is_ok());
    let changes = store.changes_since(0);
    assert_eq!(changes.len(), 1);
    assert!(changes[0].changed_outside, "a directory is not an absent file");
    let outcome = store.rewind(0);
    assert_eq!(outcome.failed, std::slice::from_ref(&created));
    assert_eq!(outcome.kept, Vec::<PathBuf>::new());
    assert_eq!(store.turns().len(), 1, "the turns stay");
    assert!(created.is_dir(), "the directory is left alone");
}

#[cfg(unix)]
#[test]
fn a_read_error_keeps_the_turns_on_a_retry() {
    let place = Place::new("unreadable");
    let a = place.root().join("src/a.txt");
    let store = CheckpointStore::open(place.files());
    store.begin_turn("m-1", "one");
    store.record_before(&a);
    assert!(std::fs::write(&a, "2").is_ok());
    store.record_after(&a);
    assert!(std::fs::set_permissions(&a, mode(0o000)).is_ok());
    if std::fs::read(&a).is_err() {
        let changes = store.changes_since(0);
        assert_eq!(changes.len(), 1);
        assert!(changes[0].changed_outside);
        assert_eq!(store.rewind(0).failed, std::slice::from_ref(&a));
        assert_eq!(store.turns().len(), 1);
        assert_eq!(
            store.rewind(0).failed,
            std::slice::from_ref(&a),
            "a retry still reports it"
        );
        assert_eq!(store.turns().len(), 1);
        assert!(std::fs::set_permissions(&a, mode(0o644)).is_ok());
        assert_eq!(store.rewind(0).restored, [a]);
        assert!(store.turns().is_empty());
        assert_eq!(place.file("src/a.txt").as_deref(), Some("one"));
    }
}

#[cfg(unix)]
#[test]
fn a_put_back_that_cannot_write_leaves_the_file_whole_and_can_be_retried() {
    let place = Place::new("whole");
    let a = place.root().join("src/a.txt");
    let store = CheckpointStore::open(place.files());
    store.begin_turn("m-1", "one");
    store.record_before(&a);
    assert!(std::fs::write(&a, "two").is_ok());
    store.record_after(&a);

    assert!(std::fs::set_permissions(place.root().join("src"), mode(0o555)).is_ok());
    if std::fs::write(place.root().join("src/probe"), "").is_ok() {
        return; // Root writes there all the same.
    }
    assert_eq!(store.rewind(0).failed, std::slice::from_ref(&a));
    assert_eq!(place.file("src/a.txt").as_deref(), Some("two"));

    assert!(std::fs::set_permissions(place.root().join("src"), mode(0o755)).is_ok());
    let store = CheckpointStore::open(place.files());
    assert_eq!(store.rewind(0).restored, [a], "also after a restart");
    assert_eq!(place.file("src/a.txt").as_deref(), Some("one"));
}

#[cfg(unix)]
#[test]
fn a_put_back_keeps_the_mode_and_the_link_and_leaves_nothing_beside_it() {
    use std::os::unix::fs::PermissionsExt;

    let place = Place::new("mode");
    let script = place.0.join("outside/a.txt");
    let link = place.root().join("src/link.txt");
    assert!(std::os::unix::fs::symlink(&script, &link).is_ok());
    assert!(std::fs::set_permissions(&script, mode(0o755)).is_ok());
    let store = CheckpointStore::open(place.files());
    store.begin_turn("m-1", "one");
    store.record_before(&link);
    assert!(std::fs::write(&link, "two").is_ok());
    store.record_after(&link);

    assert_eq!(store.rewind(0).restored.len(), 1);
    assert!(link.is_symlink());
    assert_eq!(std::fs::read_to_string(&script).ok().as_deref(), Some("elsewhere"));
    let bits = std::fs::metadata(&script).map(|meta| meta.permissions().mode() & 0o777);
    assert_eq!(bits.ok(), Some(0o755));
    let beside = std::fs::read_dir(place.0.join("outside")).map(Iterator::count);
    assert_eq!(beside.ok(), Some(1));
}

#[cfg(unix)]
#[test]
fn a_created_file_that_is_already_gone_is_put_back() {
    let place = Place::new("gone");
    let created = place.root().join("src/created.txt");
    let store = CheckpointStore::open(place.files());
    store.begin_turn("m-1", "one");
    store.record_before(&created);
    assert!(std::fs::write(&created, "new").is_ok());
    store.record_after(&created);

    assert!(std::fs::set_permissions(place.root().join("src"), mode(0o555)).is_ok());
    if std::fs::write(place.root().join("src/probe"), "").is_ok() {
        return; // Root writes there all the same.
    }
    assert_eq!(store.rewind(0).failed, std::slice::from_ref(&created));
    assert_eq!(store.turns().len(), 1);

    assert!(std::fs::set_permissions(place.root().join("src"), mode(0o755)).is_ok());
    let outcome = store.rewind(0);
    assert!(outcome.failed.is_empty() && outcome.kept.is_empty());
    assert_eq!(outcome.restored, [created]);
    assert!(store.turns().is_empty());
}

#[cfg(unix)]
struct Writer;

#[cfg(unix)]
impl ToolExecutor for Writer {
    fn specs(&self) -> Vec<ez_models::ToolSpec> {
        Vec::new()
    }

    async fn execute(
        &self,
        _name: &str,
        input: serde_json::Value,
        place: ez_core::CallPlace,
    ) -> ez_protocol::ToolResult {
        let path = input
            .get("path")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let content = input
            .get("content")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        assert!(std::fs::write(place.cwd.join(path), content).is_ok());
        ez_protocol::ToolResult::Ok { output: json!("ok") }
    }
}

#[cfg(unix)]
fn session_in(place: &Place, bus: ez_core::EventBus) -> ez_core::Session {
    use ez_core::{Session, SessionSetup, SessionStore};
    use ez_protocol::{ModelId, PermissionRules};

    Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: place.root(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules::default(),
        effort: ez_protocol::Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: SessionStore::open(place.files()).ok(),
    })
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_symlink_put_back_names_the_project_path() {
    use ez_core::{AllowTrustedGate, EventBus, TurnEnd};
    use ez_models::fake::{FakeProvider, FakeTurn};
    use ez_protocol::Event;
    use tokio_util::sync::CancellationToken;

    let place = Place::new("message");
    let root = place.root();
    let real = root.join("src/a.txt");
    assert!(std::os::unix::fs::symlink(&real, root.join("link.txt")).is_ok());
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = session_in(&place, bus);
    let steps = vec![
        FakeTurn::Tool {
            name: "write".to_owned(),
            input: json!({ "path": "link.txt", "content": "written" }),
        },
        FakeTurn::Tool {
            name: "write".to_owned(),
            input: json!({ "path": "src/a.txt", "content": "second" }),
        },
        FakeTurn::Text(vec!["did one".to_owned()]),
    ];
    assert_eq!(
        session
            .run_turn(
                "one",
                &FakeProvider::new(steps),
                &Writer,
                &AllowTrustedGate,
                CancellationToken::new()
            )
            .await,
        TurnEnd::Done("did one".to_owned())
    );
    assert!(std::fs::set_permissions(&real, mode(0o444)).is_ok());
    assert!(!session.rewind(0).await);
    let told: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            Event::SessionError { message, .. } => Some(message),
            _ => None,
        })
        .collect();
    assert_eq!(told.len(), 1);
    assert!(
        told[0].contains("src/a.txt"),
        "the user sees the project path: {}",
        told[0]
    );
    assert!(!told[0].contains(root.display().to_string().as_str()));
    assert!(std::fs::set_permissions(&real, mode(0o644)).is_ok());
    assert!(session.rewind(0).await);
    assert_eq!(place.file("src/a.txt").as_deref(), Some("one"));
}
