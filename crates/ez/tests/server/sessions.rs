//! Opening sessions whose log cannot be read or was never written.

use ez_protocol::{Event, ModelId, PermissionMode, SessionAction, Standing, UiAction, UiUpdate};
use serde_json::json;

use crate::prompt;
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

#[test]
fn the_window_that_asked_gets_its_message_and_key_question_back() -> Fallible {
    let home = Home::new("origin-window")?;
    let _server = home.server()?;
    let mut first = home.window()?;
    let mut second = home.window()?;
    first.tell("s-1", SessionAction::SetMode(PermissionMode::Ask))?;
    second.tell(
        "s-1",
        SessionAction::SwitchModel(ModelId {
            provider: "nowhere".to_owned(),
            id: "none".to_owned(),
        }),
    )?;
    second.tell("s-1", SessionAction::Prompt("hello".to_owned()))?;
    let text = second.until(|update| match update {
        UiUpdate::GiveBack(id, text) if id == "s-1" => Some(text),
        _ => None,
    })?;
    assert_eq!(text, "hello");
    let provider = second.until(|update| match update {
        UiUpdate::NoKey {
            session_id, provider, ..
        } if session_id == "s-1" => Some(provider),
        _ => None,
    })?;
    assert_eq!(provider, "nowhere");
    let seen = first.waiting();
    assert!(
        !seen.iter().any(|update| {
            let text = update.to_string();
            text.contains("GiveBack") || text.contains("NoKey")
        }),
        "{seen:?}"
    );
    Ok(())
}

#[test]
fn a_broken_log_closes_its_tab_and_never_gets_appended_to() -> Fallible {
    let home = Home::new("broken-close")?;
    let sessions = home.root.join("state/ezcode/sessions");
    std::fs::create_dir_all(&sessions)?;
    let path = sessions.join("s-1.jsonl");
    std::fs::write(&path, "{not json}\n")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    window.act(&UiAction::Open("s-1".to_owned()))?;
    let (text, sub, error) = window.until(|update| match update {
        UiUpdate::Toast { text, sub, error } => Some((text, sub, error)),
        _ => None,
    })?;
    assert_eq!((text.as_str(), error), ("cannot open session", true));
    let sub = sub.ok_or("no reason shown")?;
    assert!(sub.contains("s-1.jsonl"), "{sub}");
    let closed = window.until(|update| match update {
        UiUpdate::CloseTab(id) => Some(id),
        _ => None,
    })?;
    assert_eq!(closed, "s-1");
    window.tell("s-1", SessionAction::Prompt("hello".to_owned()))?;
    window.until(|update| matches!(update, UiUpdate::GiveBack(..)).then_some(()))?;
    assert_eq!(std::fs::read_to_string(&path)?, "{not json}\n");
    assert!(home.model.asked_nothing());
    Ok(())
}

#[test]
fn a_window_brings_its_address_to_a_session_that_is_open() -> Fallible {
    let (home, elsewhere) = (Home::new("address-old")?, Home::new("address-new")?);
    let _server = home.server()?;
    let mut first = home.window()?;
    first.tell("s-1", prompt("hello"))?;
    home.model.asked()?.begin("from the old")?.end("")?;
    first.hears("from the old")?;

    let mut config = home.config();
    config.base_url = Some(elsewhere.model.address.clone());
    let mut second = home.window_with(&config)?;
    second.act(&UiAction::Open("s-1".to_owned()))?;
    second.tell("s-1", prompt("and now"))?;
    elsewhere.model.asked()?.begin("from the new")?.end("")?;
    second.hears("from the new")?;

    first.tell("s-2", prompt("another one"))?;
    home.model.asked()?.begin("still the old")?.end("")?;
    first.hears("still the old")
}

#[test]
fn a_window_that_joins_later_is_told_the_branch() -> Fallible {
    let home = Home::new("branch")?;
    std::fs::create_dir_all(home.work().join(".git"))?;
    std::fs::write(home.work().join(".git/HEAD"), "ref: refs/heads/fix/cart\n")?;
    let _server = home.server()?;
    let mut first = home.window()?;
    first.tell("s-1", prompt("go"))?;
    let reply = home.model.asked()?.begin("one ")?;
    first.hears("one")?;

    let mut second = home.window()?;
    second.act(&UiAction::Open("s-1".to_owned()))?;
    let branch = second.until(|update| match update {
        UiUpdate::Branch(_, branch) => Some(branch),
        _ => None,
    })?;
    assert_eq!(branch.as_deref(), Some("fix/cart"));
    reply.end("two")
}
