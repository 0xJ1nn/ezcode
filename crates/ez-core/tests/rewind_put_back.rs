//! Turn borders from the log, and how a failed put_back is tried again.

use std::path::PathBuf;

#[cfg(unix)]
use ez_core::CheckpointStore;
use ez_core::{EventBus, PermissionRules, Session, SessionSetup, SessionStore};
use ez_models::Effort;
use ez_protocol::{Event, MemberState, ModelId};

struct Place(PathBuf);

impl Place {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ez-rewind-detail-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        assert!(std::fs::create_dir_all(&path).is_ok());
        // On a Mac the folder for temporary files is behind a link.
        Self(path.canonicalize().unwrap_or(path))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn user(id: &str, text: &str) -> Event {
    Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: id.to_owned(),
        text: text.to_owned(),
        images: Vec::new(),
    }
}

fn status(state: MemberState) -> Event {
    Event::Status {
        session_id: "s-1".to_owned(),
        member: "solo".to_owned(),
        state,
    }
}

#[tokio::test]
async fn a_note_before_the_first_status_does_not_shift_turns_when_adopting() {
    let place = Place::new("early-note");
    let root = place.0.join("project");
    let opened = SessionStore::open(place.0.join("state"));
    assert!(opened.is_ok(), "session store opens");
    let Ok(store) = opened else {
        return;
    };
    let events = [
        user("m-1", "one"),
        status(MemberState::Thinking),
        status(MemberState::Idle),
        user("m-2", "two"),
        // A note read before the turn's first Status is still part of that turn.
        user("m-3", "use tabs"),
        status(MemberState::Thinking),
        status(MemberState::Idle),
    ];
    let lines: String = events
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap_or_default()))
        .collect();
    assert!(std::fs::write(store.log_path("s-1"), lines).is_ok());
    let saved = store.load("s-1");
    assert!(saved.is_ok(), "log loads");
    let Ok(saved) = saved else {
        return;
    };
    let session = Session::resume(
        SessionSetup {
            id: "s-1".to_owned(),
            cwd: root,
            model: ModelId {
                provider: "fake".to_owned(),
                id: "scripted".to_owned(),
            },
            rules: PermissionRules::default(),
            effort: Effort::Medium,
            system_prompt: String::new(),
            bus: EventBus::default(),
            log: Some(store),
        },
        &saved,
    );
    let turns = session.checkpoints.turns();
    assert_eq!(
        turns.iter().map(|point| point.label.as_str()).collect::<Vec<_>>(),
        ["one", "two"],
        "the early note did not start a turn"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn an_edit_after_a_failed_put_back_is_kept_on_retry() {
    let place = Place::new("partial");
    let file = place.0.join("a.txt");
    let store = CheckpointStore::open(place.0.join("files"));
    assert!(std::fs::write(&file, "one").is_ok());
    store.begin_turn("m-1", "one");
    store.record_before(&file);
    assert!(std::fs::write(&file, "2").is_ok());
    store.record_after(&file);
    store.begin_turn("m-2", "two");
    store.record_before(&file);
    assert!(std::fs::write(&file, "3").is_ok());
    store.record_after(&file);

    use std::os::unix::fs::PermissionsExt;
    let mode = |bits| std::fs::Permissions::from_mode(bits);
    assert!(std::fs::set_permissions(&file, mode(0o444)).is_ok());
    let failed = store.rewind(0).failed;
    assert_eq!(failed.len(), 1, "the put_back failed");
    assert_eq!(failed[0], file);
    assert_eq!(store.turns().len(), 2, "the turns stay");

    // The user takes the file over before the retry.
    assert!(std::fs::set_permissions(&file, mode(0o644)).is_ok());
    assert!(std::fs::write(&file, "mine").is_ok());
    let outcome = store.rewind(0);
    assert!(outcome.failed.is_empty() && outcome.restored.is_empty());
    assert_eq!(outcome.kept, std::slice::from_ref(&file));
    assert_eq!(std::fs::read_to_string(&file).ok().as_deref(), Some("mine"));
    assert!(store.turns().is_empty());
}

#[cfg(unix)]
#[test]
fn a_linked_folder_resolves_before_applying_parent_dir() {
    let place = Place::new("linked-folder");
    let elsewhere = place.0.join("elsewhere");
    let real = elsewhere.join("dir");
    assert!(std::fs::create_dir_all(&real).is_ok());
    assert!(std::fs::write(elsewhere.join("a.txt"), "elsewhere").is_ok());
    let root = place.0.join("project");
    assert!(std::fs::create_dir_all(&root).is_ok());
    assert!(std::os::unix::fs::symlink(&real, root.join("link")).is_ok());

    let store = CheckpointStore::default();
    store.begin_turn("m-1", "one");
    let via_link = root.join("link/../a.txt");
    let direct = root.join("a.txt");
    store.record_before(&via_link);
    assert!(std::fs::write(&via_link, "written").is_ok());
    store.record_after(&via_link);
    let changes = store.changes_since(0);
    assert_eq!(changes.len(), 1);
    assert_eq!(
        changes[0].path,
        elsewhere.join("a.txt"),
        "the folder link is resolved before `..`"
    );
    assert_eq!(changes[0].before.as_deref(), Some(b"elsewhere".as_slice()));
    assert_eq!(changes[0].after.as_deref(), Some(b"written".as_slice()));

    store.record_before(&direct);
    assert!(std::fs::write(&direct, "root").is_ok());
    store.record_after(&direct);
    assert_eq!(store.changes_since(0).len(), 2, "a different file has its own key");
}
