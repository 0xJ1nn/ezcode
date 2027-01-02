//! End-to-end tests proving `ez-server` loads `ez-crew`, `ez-looks`, and `ez-widgets` live for windows.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use ez_client::Heard;
use ez_protocol::{
    Config, CrewAsk, CrewNews, CrewPlace, Environment, LookPackPlace, LooksAsk, LooksNews, Start, UiAction, UiUpdate,
    WidgetPart, WidgetScope, WidgetSignals, WidgetsAsk, WidgetsNews,
};
use ez_server::host_here;

type Checked<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn temp_project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ez-server-desktop-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn recv_matching<F, T>(rx: &mpsc::Receiver<UiUpdate>, mut extract: F) -> Checked<T>
where
    F: FnMut(UiUpdate) -> Option<T>,
{
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Err("timed out waiting for UiUpdate".into());
        }
        let update = rx.recv_timeout(left)?;
        if let Some(found) = extract(update) {
            return Ok(found);
        }
    }
}

#[test]
fn host_serves_live_crew_looks_and_widgets_from_project_files() -> Checked {
    let root = temp_project("all");
    // 1. Real crew member + role + mine.jsonc override.
    fs::create_dir_all(root.join(".ez/roles"))?;
    fs::write(
        root.join(".ez/roles/release-lead.md"),
        "---\nname: Release Lead\n---\nShips versions safely.\n",
    )?;
    fs::create_dir_all(root.join(".ez/crew/iris"))?;
    fs::write(
        root.join(".ez/crew/iris/member.md"),
        "---\nname: Iris\nrole: release-lead\ndoes: Ships clean releases\ntags: [release, quality]\n---\nCalm and exact.\n",
    )?;
    fs::write(
        root.join(".ez/crew/iris/mine.jsonc"),
        "// personal look\n{ \"look\": \"miso/miso\" }\n",
    )?;

    // 2. Real look pack with validated picture asset.
    fs::create_dir_all(root.join(".ez/packs/miso"))?;
    fs::write(root.join(".ez/packs/miso/here.png"), b"png")?;
    fs::write(
        root.join(".ez/packs/miso/pack.json"),
        r#"{
          "pack": 1,
          "name": "miso",
          "title": "Miso",
          "license": "MIT",
          "looks": {
            "miso": {
              "draw": "picture",
              "name": "Miso Cat",
              "states": { "here": "here.png" }
            }
          }
        }"#,
    )?;

    // 3. Real declarative form widget reading RELEASE.md checklist with fits_file auto-selection.
    fs::write(
        root.join("RELEASE.md"),
        "- [x] Run tests\n- [x] Tag commit\n- [ ] Publish notes\n",
    )?;
    fs::create_dir_all(root.join(".ez/widgets/release"))?;
    fs::write(
        root.join(".ez/widgets/release/widget.json"),
        r#"{
          "widget": 1,
          "name": "Release checklist",
          "about": "Tracks steps in RELEASE.md",
          "from": { "file": "RELEASE.md", "read": "checklist" },
          "show": { "look": "bar" },
          "fits_file": "RELEASE.md"
        }"#,
    )?;

    let (tx, rx) = mpsc::channel();
    let host = host_here(
        Start {
            cfg: Config::default(),
            saved: Config::default(),
            cwd: root.clone(),
            env: Environment::current(),
            opens_left: false,
            no_agents_md: true,
            reads_files: false,
        },
        Arc::new(move |heard| {
            if let Heard::Update(update) = heard {
                let _ = tx.send(*update);
            }
        }),
    );

    // Crew
    assert!(host.act(UiAction::Crew(root.clone(), CrewAsk::List)));
    let CrewNews::List { members, problems, .. } = recv_matching(&rx, |u| match u {
        UiUpdate::Crew(_, news) => Some(news),
        _ => None,
    })?
    else {
        return Err("expected CrewNews::List".into());
    };
    assert!(problems.is_empty(), "{problems:?}");
    let iris = members
        .iter()
        .find(|m| m.slug == "iris")
        .ok_or("missing project crew member iris")?;
    assert_eq!(iris.name, "Iris");
    assert_eq!(iris.role_title.as_deref(), Some("Release Lead"));
    assert_eq!(iris.look.as_deref(), Some("miso/miso"));
    assert_eq!(iris.place, CrewPlace::Project);
    assert_eq!(iris.status, "ready");

    // Looks
    assert!(host.act(UiAction::Looks(root.clone(), LooksAsk::List)));
    let LooksNews::List { packs, problems } = recv_matching(&rx, |u| match u {
        UiUpdate::Looks(_, news) => Some(news),
        _ => None,
    })?
    else {
        return Err("expected LooksNews::List".into());
    };
    assert!(problems.is_empty(), "{problems:?}");
    let miso = packs
        .iter()
        .find(|p| p.name == "miso")
        .ok_or("missing project look pack miso")?;
    assert_eq!(miso.title, "Miso");
    assert_eq!(miso.place, LookPackPlace::Project);
    assert_eq!(miso.looks.len(), 1);
    assert_eq!(miso.looks[0].resolved_state, "here");

    // Widgets: auto-selected when RELEASE.md exists, renders real checklist progress bar.
    assert!(host.act(UiAction::Widgets(
        root.clone(),
        WidgetsAsk::Load {
            signals: WidgetSignals {
                has_changes: true,
                has_plan: true,
                ..WidgetSignals::default()
            },
            dismissed: Vec::new(),
        },
    )));
    let WidgetsNews::Loaded {
        selected_builtins,
        custom,
        problems,
    } = recv_matching(&rx, |u| match u {
        UiUpdate::Widgets(_, news) => Some(news),
        _ => None,
    })?;
    assert!(problems.is_empty(), "{problems:?}");
    assert!(selected_builtins.contains(&"changes".to_owned()));
    assert!(selected_builtins.contains(&"todo".to_owned()));
    let release = custom
        .iter()
        .find(|w| w.slug == "release")
        .ok_or("missing custom widget release")?;
    assert_eq!(release.place, WidgetScope::Project);
    assert!(release.selected);
    assert_eq!(
        release.parts,
        vec![WidgetPart::Bar {
            label: "Release checklist".to_owned(),
            done: "2".to_owned(),
            total: "3".to_owned(),
            percent: 67,
        }]
    );

    // Dismissing the custom widget marks it unselected.
    assert!(host.act(UiAction::Widgets(
        root.clone(),
        WidgetsAsk::Load {
            signals: WidgetSignals::default(),
            dismissed: vec!["release".to_owned()],
        },
    )));
    let WidgetsNews::Loaded { custom, .. } = recv_matching(&rx, |u| match u {
        UiUpdate::Widgets(_, news) => Some(news),
        _ => None,
    })?;
    let release = custom
        .iter()
        .find(|w| w.slug == "release")
        .ok_or("missing custom widget release after dismiss")?;
    assert!(!release.selected);

    host.end();
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
