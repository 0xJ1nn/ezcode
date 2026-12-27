use std::time::{Duration, SystemTime};

use super::*;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ez-shadow-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[tokio::test]
async fn sessions_that_start_at_the_same_time_all_get_a_shadow() {
    let dir = temp_dir("concurrent");
    assert!(std::fs::create_dir_all(dir.join("project/node_modules")).is_ok());
    for file in ["a.txt", "node_modules/b.txt"] {
        assert!(std::fs::write(dir.join("project").join(file), "text").is_ok());
    }
    let (state, project) = (dir.join("shadow"), dir.join("project"));
    let look = |id: &'static str| {
        let (state, project) = (&state, &project);
        async move {
            Shadow::open_with(state, project, id, None, GIT_TIMEOUT)
                .await?
                .take()
                .await
        }
    };
    let (one, two, three, four) = tokio::join!(look("1"), look("2"), look("3"), look("4"));
    assert!(one.is_some());
    assert_eq!([&two, &three, &four], [&one; 3]);
    let left = std::fs::read_dir(&state).map(|entries| entries.flatten().count());
    assert_eq!(left.ok(), Some(1), "nothing is left of the ones that came second");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn session_ids_with_a_dot_do_not_share_a_temporary_index() {
    let dir = temp_dir("dots");
    assert!(std::fs::create_dir_all(dir.join("project")).is_ok());
    assert!(std::fs::write(dir.join("project/a.txt"), "text").is_ok());
    let (state, project) = (dir.join("shadow"), dir.join("project"));
    let first = Shadow::open_with(&state, &project, "s-1.foo", None, GIT_TIMEOUT).await;
    assert!(first.is_some());
    let store = std::fs::read_dir(&state)
        .ok()
        .and_then(|mut entries| entries.next())
        .and_then(Result::ok)
        .map(|entry| entry.path());
    let Some(store) = store else {
        return;
    };
    // Both `index-s-1.foo` and `index-s-1.bar` would use `index-s-1.copy` with `with_extension`.
    assert!(std::fs::create_dir(store.join("index-s-1.copy")).is_ok());
    let (foo, bar) = tokio::join!(
        async {
            Shadow::open_with(&state, &project, "s-1.foo", None, GIT_TIMEOUT)
                .await?
                .take()
                .await
        },
        async {
            Shadow::open_with(&state, &project, "s-1.bar", None, GIT_TIMEOUT)
                .await?
                .take()
                .await
        },
    );
    assert!(foo.is_some() && bar.is_some());
    assert!(store.join("index-last").exists(), "the index was copied aside");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn home_root_and_shadow_folder_are_skipped() {
    let dir = temp_dir("broad");
    let home = dir.join("users/me");
    let project = home.join("project");
    let state = home.join("state/shadow");
    assert!(std::fs::create_dir_all(&project).is_ok());
    assert!(std::fs::create_dir_all(&state).is_ok());
    let root = PathBuf::from(if cfg!(windows) { r"C:\" } else { "/" });

    assert!(
        Shadow::open_with(&state, &root, "s-1", Some(home.clone()), GIT_TIMEOUT)
            .await
            .is_none()
    );
    assert!(
        Shadow::open_with(&state, &home, "s-1", Some(home.clone()), GIT_TIMEOUT)
            .await
            .is_none()
    );
    assert!(
        Shadow::open_with(&state, &dir.join("users"), "s-1", Some(home.clone()), GIT_TIMEOUT)
            .await
            .is_none()
    );
    assert!(
        Shadow::open_with(&state, &state, "s-1", Some(home.clone()), GIT_TIMEOUT)
            .await
            .is_none()
    );
    assert!(
        Shadow::open_with(&state, &state.join("nested"), "s-1", Some(home.clone()), GIT_TIMEOUT)
            .await
            .is_none()
    );
    assert!(
        Shadow::open_with(&state, &project, "s-1", Some(home), GIT_TIMEOUT)
            .await
            .is_some()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn shadow_folder_inside_project_is_excluded_even_for_existing_store() {
    let dir = temp_dir("self-exclude");
    let project = dir.join("project");
    let state = project.join("sub[1]/shadow");
    assert!(std::fs::create_dir_all(&state).is_ok());
    assert!(std::fs::write(project.join("a.txt"), "hello").is_ok());

    let shadow = Shadow::open_with(&state, &project, "s-1", None, GIT_TIMEOUT).await;
    assert!(shadow.is_some(), "project with shadow below it should open");
    if let Some(shadow) = shadow {
        let exclude = shadow.store.join("info/exclude");
        assert!(std::fs::write(&exclude, MADE).is_ok());

        let reopened = Shadow::open_with(&state, &project, "s-2", None, GIT_TIMEOUT).await;
        assert!(reopened.is_some(), "existing store should reopen");
        if let Some(reopened) = reopened {
            let first = reopened.take().await;
            assert!(first.is_some());
            let listed = reopened.git(&["ls-files", "-z"], None).await.unwrap_or_default();
            let files: Vec<String> = listed
                .split(|byte| *byte == 0)
                .filter(|path| !path.is_empty())
                .map(|path| String::from_utf8_lossy(path).into_owned())
                .collect();
            assert_eq!(files, vec!["a.txt"]);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn missing_index_last_falls_back_to_head_for_age() {
    let dir = temp_dir("age");
    let (state, project) = (dir.join("shadow"), dir.join("project"));
    assert!(std::fs::create_dir_all(&project).is_ok());
    let shadow = Shadow::open_with(&state, &project, "s-1", None, GIT_TIMEOUT).await;
    assert!(shadow.is_some(), "shadow should open");
    if let Some(shadow) = shadow {
        assert!(!shadow.is_old());
        let old = SystemTime::now() - KEEP - Duration::from_secs(60);
        let head = std::fs::File::options().write(true).open(shadow.store.join("HEAD"));
        assert!(head.and_then(|file| file.set_modified(old)).is_ok());
        assert!(shadow.is_old());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn snapshot_skips_when_file_count_exceeds_limit() {
    let dir = temp_dir("limit");
    let (state, project) = (dir.join("shadow"), dir.join("project"));
    assert!(std::fs::create_dir_all(&project).is_ok());
    for name in ["a.txt", "b.txt", "c.txt"] {
        assert!(std::fs::write(project.join(name), name).is_ok());
    }
    let shadow = Shadow::open_with(&state, &project, "s-1", None, GIT_TIMEOUT).await;
    assert!(shadow.is_some(), "shadow should open");
    if let Some(mut shadow) = shadow {
        shadow.max_files = 2;
        assert!(shadow.take().await.is_none());
        assert!(!shadow.store.join("index-last").exists());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn timed_out_git_call_returns_none() {
    let dir = temp_dir("timeout");
    let (state, project) = (dir.join("shadow"), dir.join("project"));
    assert!(std::fs::create_dir_all(&project).is_ok());
    assert!(std::fs::write(project.join("a.txt"), "text").is_ok());
    let shadow = Shadow::open_with(&state, &project, "s-1", None, GIT_TIMEOUT).await;
    assert!(shadow.is_some(), "shadow should open");
    if let Some(mut shadow) = shadow {
        shadow.timeout = Duration::ZERO;
        assert!(shadow.take().await.is_none());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
