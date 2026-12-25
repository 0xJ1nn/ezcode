//! Opening sessions whose log cannot be read or was never written.

use ez_core::PermissionMode;
use ez_protocol::Event;
use ez_tui::store::Standing;
use ez_tui::{SessionAction, UiAction, UiUpdate};
use serde_json::json;

use crate::support::{Fallible, Home, Window};

fn opens(window: &mut Window, id: &str) -> Fallible<(Vec<Event>, Standing)> {
    window.act(&UiAction::Open(id.to_owned()))?;
    window.until(|update| match update {
        UiUpdate::Replay { events, standing, .. } => Some(Ok((events, standing))),
        UiUpdate::Toast { text, sub, .. } => Some(Err(format!("{text}: {sub:?}").into())),
        _ => None,
    })?
}

fn shelf(home: &Home, draft: &str) -> Fallible {
    let shelf = home.root.join("state/ezcode/server/left.json");
    std::fs::create_dir_all(shelf.parent().ok_or("no shelf folder")?)?;
    let kept = json!({
        "s-1": {
            "cwd": home.work(),
            "draft": draft,
            "queue": [],
            "opens": false
        }
    });
    std::fs::write(&shelf, serde_json::to_vec(&kept)?)?;
    Ok(())
}

#[test]
fn a_broken_log_is_shown_even_when_a_draft_was_left() -> Fallible {
    let home = Home::new("broken-draft")?;
    let sessions = home.root.join("state/ezcode/sessions");
    std::fs::create_dir_all(&sessions)?;
    std::fs::write(sessions.join("s-1.jsonl"), "{not json}\n")?;
    shelf(&home, "half a sent")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    window.act(&UiAction::Open("s-1".to_owned()))?;
    let (text, sub, error) = window.until(|update| match update {
        UiUpdate::Toast { text, sub, error } => Some((text, sub, error)),
        _ => None,
    })?;
    assert_eq!((text.as_str(), error), ("cannot open session", true));
    let sub = sub.ok_or("no reason shown")?;
    assert!(sub.contains("s-1.jsonl") && sub.contains("line 1"), "{sub}");

    window.tell("s-1", crate::prompt("hello"))?;
    let message = window.until(|update| match update {
        UiUpdate::Event(Event::SessionError { message, .. }) => Some(message),
        _ => None,
    })?;
    assert!(message.contains("s-1.jsonl"), "{message}");
    window.until(|update| match update {
        UiUpdate::GiveBack(_, text) => (text == "hello").then_some(()),
        _ => None,
    })?;
    window.tell("s-1", SessionAction::Queue("later".to_owned()))?;
    window.tell("s-1", SessionAction::Run("ls".to_owned()))?;
    let given = window.until(|update| match update {
        UiUpdate::GiveBack(_, text) => Some(text),
        _ => None,
    })?;
    assert_eq!(given, "!ls");
    assert_eq!(std::fs::read_to_string(sessions.join("s-1.jsonl"))?, "{not json}\n");
    Ok(())
}

#[test]
fn a_draft_that_was_never_sent_opens_without_a_log() -> Fallible {
    let home = Home::new("draft-no-log")?;
    shelf(&home, "half a sent")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    let (events, standing) = opens(&mut window, "s-1")?;
    assert!(events.is_empty());
    assert_eq!(standing.draft, "half a sent");
    Ok(())
}

#[test]
fn a_live_session_without_a_log_opens_without_a_toast() -> Fallible {
    let home = Home::new("live-no-log")?;
    let _server = home.server()?;
    let mut first = home.window()?;
    first.tell("s-1", SessionAction::SetMode(PermissionMode::Ask))?;
    first.until(|update| matches!(update, UiUpdate::Mode(..)).then_some(()))?;
    let mut second = home.window()?;
    let (events, standing) = opens(&mut second, "s-1")?;
    assert!(events.is_empty());
    assert_eq!(standing.mode, PermissionMode::Ask);
    Ok(())
}
