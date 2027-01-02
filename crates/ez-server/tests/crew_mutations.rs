//! End-to-end tests proving live crew member CRUD, group chat + mentions, 4-phase meetings, and custom look resolution.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use ez_client::Heard;
use ez_protocol::{
    Config, CrewAsk, CrewMemberDraft, CrewNews, CrewPlace, CrewScheduleRow, Environment, LooksAsk, LooksNews,
    MeetingActionRow, Start, UiAction, UiUpdate,
};
use ez_server::host_here;

type Checked<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn temp_project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ez-server-crew-{name}-{}", std::process::id()));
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
fn crew_member_chat_meeting_and_custom_look_round_trip() -> Checked {
    let root = temp_project("crud");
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

    // 1. Create a real crew member via SaveMember -> writes member.md + schedules.json.
    assert!(host.act(UiAction::Crew(
        root.clone(),
        CrewAsk::SaveMember(Box::new(CrewMemberDraft {
            slug: "wren".to_owned(),
            name: "Wren".to_owned(),
            role: Some("issue-scout".to_owned()),
            does: "Reads new issues every morning".to_owned(),
            tags: vec!["upkeep".to_owned(), "release".to_owned()],
            model: Some("google/gemini-flash".to_owned()),
            look: Some("jelly/moss".to_owned()),
            character: "Friendly and concise.".to_owned(),
            schedules: vec![CrewScheduleRow {
                when: "weekday 08:00".to_owned(),
                task: "Triage new issues".to_owned(),
                enabled: true,
                valid: true,
            }],
            place: CrewPlace::Project,
        })),
    )));
    let CrewNews::List { members, problems, .. } = recv_matching(&rx, |u| match u {
        UiUpdate::Crew(_, news) => Some(news),
        _ => None,
    })?
    else {
        return Err("expected CrewNews::List after save".into());
    };
    assert!(problems.is_empty(), "{problems:?}");
    let wren = members
        .iter()
        .find(|m| m.slug == "wren")
        .ok_or("saved member wren missing")?;
    assert_eq!(wren.name, "Wren");
    assert_eq!(wren.tags, vec!["upkeep", "release"]);
    assert_eq!(wren.schedules.len(), 1);
    assert!(root.join(".ez/crew/wren/member.md").is_file());

    // 2. Create a group chat and send a message mentioning @wren and #release.
    assert!(host.act(UiAction::Crew(
        root.clone(),
        CrewAsk::CreateChat {
            title: "Release".to_owned(),
            purpose: "Ship clean versions".to_owned(),
            members: vec!["wren".to_owned()],
            tags: vec!["release".to_owned()],
        },
    )));
    recv_matching(&rx, |u| matches!(u, UiUpdate::Crew(..)).then_some(()))?;

    assert!(host.act(UiAction::Crew(
        root.clone(),
        CrewAsk::SendChat {
            chat_id: "release".to_owned(),
            from: "you".to_owned(),
            body: "Hey @wren check #release notes".to_owned(),
        },
    )));
    let CrewNews::List { chats, .. } = recv_matching(&rx, |u| match u {
        UiUpdate::Crew(_, news) => Some(news),
        _ => None,
    })?
    else {
        return Err("expected CrewNews::List after chat send".into());
    };
    let room = chats
        .iter()
        .find(|c| c.id == "release")
        .ok_or("missing group chat release")?;
    assert_eq!(room.messages.len(), 1);
    assert_eq!(room.messages[0].mentions, vec!["wren"]);

    // 3. Create a meeting, submit blind view, decide with action item, and start action session.
    assert!(host.act(UiAction::Crew(
        root.clone(),
        CrewAsk::CreateMeeting {
            question: "Where do jobs live?".to_owned(),
            members: vec!["wren".to_owned()],
            chair: "wren".to_owned(),
        },
    )));
    let CrewNews::List { meetings, .. } = recv_matching(&rx, |u| match u {
        UiUpdate::Crew(_, news) => Some(news),
        _ => None,
    })?
    else {
        return Err("expected meeting list".into());
    };
    let mid = meetings[0].id.clone();
    assert_eq!(meetings[0].phase, "alone");

    assert!(host.act(UiAction::Crew(
        root.clone(),
        CrewAsk::AdvanceMeeting {
            meeting_id: mid.clone(),
            member: Some("wren".to_owned()),
            note: "Postgres in the same transaction".to_owned(),
            decision: None,
            action_items: Vec::new(),
        },
    )));
    let CrewNews::List { meetings, .. } = recv_matching(&rx, |u| match u {
        UiUpdate::Crew(_, news) => Some(news),
        _ => None,
    })?
    else {
        return Err("expected meeting differences phase".into());
    };
    assert_eq!(meetings[0].phase, "differences");

    assert!(host.act(UiAction::Crew(
        root.clone(),
        CrewAsk::AdvanceMeeting {
            meeting_id: mid.clone(),
            member: None,
            note: "Same transaction avoids lost jobs".to_owned(),
            decision: Some("Store jobs in Postgres".to_owned()),
            action_items: vec![MeetingActionRow {
                owner: "wren".to_owned(),
                task: "Add job table migration".to_owned(),
            }],
        },
    )));
    let CrewNews::List { meetings, .. } = recv_matching(&rx, |u| match u {
        UiUpdate::Crew(_, news) => Some(news),
        _ => None,
    })?
    else {
        return Err("expected meeting action_items phase".into());
    };
    assert_eq!(meetings[0].phase, "action_items");
    assert_eq!(meetings[0].decision.as_deref(), Some("Store jobs in Postgres"));
    assert!(meetings[0].vault_markdown.contains("Add job table migration"));

    assert!(host.act(UiAction::Crew(
        root.clone(),
        CrewAsk::StartActionSession {
            meeting_id: mid.clone(),
            action_index: 0,
        },
    )));
    let started = recv_matching(&rx, |u| match u {
        UiUpdate::Crew(
            _,
            CrewNews::ActionSessionStarted {
                session_id,
                owner,
                task,
                ..
            },
        ) => Some((session_id, owner, task)),
        _ => None,
    })?;
    assert!(!started.0.is_empty());
    assert_eq!(started.1, "wren");
    assert_eq!(started.2, "Add job table migration");

    // 4. Register a custom look image via SetCustomLook and verify resolve_state.
    let sample_png = root.join("avatar.png");
    fs::write(&sample_png, b"png")?;
    assert!(host.act(UiAction::Looks(
        root.clone(),
        LooksAsk::SetCustomLook {
            slug: "studio-cat".to_owned(),
            title: "Studio Cat".to_owned(),
            file_path: sample_png.display().to_string(),
            member_slug: Some("wren".to_owned()),
        },
    )));
    let resolved = recv_matching(&rx, |u| match u {
        UiUpdate::Looks(
            _,
            LooksNews::CustomResolved {
                slug,
                resolved_state,
                problem,
                ..
            },
        ) => Some((slug, resolved_state, problem)),
        _ => None,
    })?;
    assert_eq!(resolved.0, "studio-cat");
    assert_eq!(resolved.1, "here");
    assert_eq!(resolved.2, None);

    host.end();
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
