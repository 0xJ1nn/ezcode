//! The background server, as separate processes see it.
#![cfg(unix)]

#[cfg(target_os = "linux")]
mod keyring;
mod screen;
mod sessions;
mod support;

use std::os::unix::fs::PermissionsExt;
use std::process::Stdio;

use ez_core::ApprovalReply;
use ez_protocol::{Event, ModelId, ToolResult};
use ez_tui::store::Standing;
use ez_tui::{SessionAction, UiAction, UiUpdate};

use support::{Fallible, Home, Window};

fn prompt(text: &str) -> SessionAction {
    SessionAction::Prompt(text.to_owned())
}

/// Opens a session in a window and returns what it said so far and where it stands.
fn open(window: &mut Window, id: &str) -> Fallible<(String, Standing)> {
    window.act(&UiAction::Open(id.to_owned()))?;
    window.until(|update| match update {
        UiUpdate::Replay { events, standing, .. } => Some((said(&events), standing)),
        _ => None,
    })
}

fn said(events: &[Event]) -> String {
    let texts = events.iter().filter_map(|event| match event {
        Event::MessageUser { text, .. } => Some(format!("> {text}\n")),
        Event::MessageDelta { text, .. } => Some(text.clone()),
        _ => None,
    });
    texts.collect()
}

fn left(window: &Window) -> Fallible<Vec<String>> {
    window.until(|update| match update {
        UiUpdate::Left(ids) => Some(ids),
        _ => None,
    })
}

fn question(update: UiUpdate) -> Option<u64> {
    match update {
        UiUpdate::Ask(_, ask) => Some(ask.number),
        _ => None,
    }
}

#[test]
fn a_turn_ends_after_its_window_closed_and_its_result_is_there() -> Fallible {
    let home = Home::new("ends")?;
    let mut server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("count the files"))?;
    let reply = home.model.asked()?.begin("There are ")?;
    window.hears("There are")?;
    window.close()?;
    reply.end("seven.")?;
    // With no window and no work left, there is nothing to stay for.
    server.ends()?;

    let _server = home.server()?;
    let mut window = home.window()?;
    assert_eq!(left(&window)?, ["s-1"]);
    let (said, standing) = open(&mut window, "s-1")?;
    assert_eq!(said, "> count the files\nThere are seven.");
    assert_eq!(standing.turn_ms, None);
    Ok(())
}

#[test]
fn a_window_joins_a_running_turn_and_misses_nothing() -> Fallible {
    let home = Home::new("joins")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("go"))?;
    let reply = home.model.asked()?.begin("one ")?;
    window.hears("one")?;
    window.tell("s-1", SessionAction::Queue("then this".to_owned()))?;
    window.act(&UiAction::Draft("s-1".to_owned(), "half a sent".to_owned()))?;
    window.until(|update| matches!(update, UiUpdate::Queue(..)).then_some(()))?;
    window.close()?;

    let mut window = home.window()?;
    assert_eq!(left(&window)?, ["s-1"]);
    let (said, standing) = open(&mut window, "s-1")?;
    assert_eq!(said, "> go\none ");
    assert!(standing.turn_ms.is_some());
    assert_eq!(
        (standing.queue, standing.draft.as_str()),
        (vec!["then this".to_owned()], "half a sent")
    );
    reply.end("two")?;
    window.hears("two")
}

#[test]
fn a_queue_goes_on_without_a_window() -> Fallible {
    let home = Home::new("queue")?;
    let mut server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("first"))?;
    let reply = home.model.asked()?.begin("a")?;
    window.tell("s-1", SessionAction::Queue("second".to_owned()))?;
    window.tell("s-1", SessionAction::Queue("dropped".to_owned()))?;
    window.tell("s-1", SessionAction::Unqueue("dropped".to_owned()))?;
    let one = |update| matches!(update, UiUpdate::Queue(_, queue) if queue == ["second"]).then_some(());
    window.until(one)?;
    window.until(one)?;
    window.close()?;
    reply.end("b")?;
    let next = home.model.asked()?;
    assert!(next.body.contains("second") && !next.body.contains("dropped"));
    next.begin("c")?.end("d")?;
    server.ends()?;
    Ok(())
}

#[test]
fn a_queued_message_that_cannot_be_sent_is_kept() -> Fallible {
    let home = Home::new("kept")?;
    let mut server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("first"))?;
    let reply = home.model.asked()?.begin("a")?;
    let nowhere = ModelId {
        provider: "nowhere".to_owned(),
        id: "none".to_owned(),
    };
    window.tell("s-1", SessionAction::SwitchModel(nowhere))?;
    window.tell("s-1", SessionAction::Queue("second".to_owned()))?;
    window.until(|update| matches!(update, UiUpdate::Queue(..)).then_some(()))?;
    window.close()?;
    reply.end("b")?;
    server.ends()?;

    let _server = home.server()?;
    let mut window = home.window()?;
    assert_eq!(left(&window)?, ["s-1"]);
    window.act(&UiAction::Open("s-1".to_owned()))?;
    window.until(|update| match update {
        UiUpdate::GiveBack(_, text) => (text == "second").then_some(()),
        UiUpdate::Replay { standing, .. } => (standing.queue == ["second"]).then_some(()),
        _ => None,
    })
}

#[test]
fn a_question_waits_for_somebody_and_the_first_answer_counts() -> Fallible {
    let home = Home::new("asks")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", SessionAction::SetMode(ez_core::PermissionMode::Ask))?;
    window.tell("s-1", prompt("go"))?;
    home.model.asked()?.run("echo done > made")?;
    let number = window.until(question)?;
    window.close()?;

    let (mut one, mut two) = (home.window()?, home.window()?);
    for window in [&mut one, &mut two] {
        let (_, standing) = open(window, "s-1")?;
        assert_eq!(standing.ask.map(|ask| ask.number), Some(number));
        assert_eq!(standing.mode, ez_core::PermissionMode::Ask);
    }
    assert!(!home.work().join("made").exists());
    one.tell("s-1", SessionAction::Approve(number, ApprovalReply::AllowOnce))?;
    for window in [&one, &two] {
        window.until(|update| matches!(update, UiUpdate::Answered(_)).then_some(()))?;
    }
    home.model.asked()?.run("echo again > made")?;
    let next = two.until(question)?;
    assert_ne!(next, number);
    // A late answer to the first question is not one to the second.
    one.tell("s-1", SessionAction::Approve(number, ApprovalReply::AllowOnce))?;
    one.tell("s-1", SessionAction::Approve(next, ApprovalReply::Deny))?;
    let refused = home.model.asked()?;
    assert_eq!(std::fs::read_to_string(home.work().join("made"))?, "done\n");
    refused.begin("ok")?.end("")?;
    two.hears("ok")
}

#[test]
fn a_command_runs_with_the_variables_of_its_window() -> Fallible {
    let home = Home::new("env")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", SessionAction::Run("echo \"$MARK\"".to_owned()))?;
    let output = window.until(|update| match update {
        UiUpdate::Event(Event::ToolResultEvent {
            result: ToolResult::Ok { output },
            ..
        }) => Some(output),
        _ => None,
    })?;
    assert!(output.to_string().contains("from this window"), "{output}");
    Ok(())
}

#[test]
fn only_the_user_can_reach_it_and_there_is_never_a_second_one() -> Fallible {
    let home = Home::new("alone")?;
    let _server = home.server()?;
    let _window = home.window()?;
    let folder = home.socket().parent().ok_or("no folder")?.metadata()?;
    assert_eq!(folder.permissions().mode() & 0o777, 0o700);
    let second = home.ez(&["server", "run"]).output()?;
    assert!(second.status.success() && second.stdout.is_empty());
    Ok(())
}

#[test]
fn a_newer_version_takes_over_once_the_running_turn_has_ended() -> Fallible {
    let home = Home::new("newer")?;
    let mut server = home.server()?;
    let mut old = home.window()?;
    old.tell("s-1", prompt("go"))?;
    let reply = home.model.asked()?.begin("one ")?;
    old.hears("one")?;
    let mut new = home.window_of(4, u64::MAX)?;
    // Until then it serves the new window too.
    assert_eq!(open(&mut new, "s-1")?.0, "> go\none ");
    reply.end("two")?;
    new.hears("two")?;
    for window in [&mut old, &mut new] {
        assert_eq!(window.word()?["Bye"]["next"], "/new/ez");
    }
    // What is said after the goodbye comes back, so the next server can have it.
    let late = UiAction::Session("s-1".to_owned(), prompt("one more"));
    old.act(&late)?;
    assert_eq!(old.word()?["Late"], serde_json::to_value(&late)?);
    drop((old, new));
    server.ends()?;
    Ok(())
}

#[test]
fn a_version_it_cannot_talk_to_waits_for_the_turn_and_not_for_an_answer() -> Fallible {
    let home = Home::new("wire")?;
    let mut server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", SessionAction::SetMode(ez_core::PermissionMode::Ask))?;
    window.tell("s-1", prompt("go"))?;
    let asked = home.model.asked()?;
    let new = home.window_of(5, u64::MAX)?;
    asked.run("echo no > made")?;
    window.until(question)?;
    window.close()?;
    assert!(new.is_closed());
    server.ends()?;
    assert!(!home.work().join("made").exists());

    let _server = home.server()?;
    let mut window = home.window()?;
    assert_eq!(left(&window)?, ["s-1"]);
    assert_eq!(open(&mut window, "s-1")?.1.ask, None);
    Ok(())
}

#[test]
fn a_turn_cut_off_by_a_crash_is_on_disk_and_can_be_tried_again() -> Fallible {
    let home = Home::new("crash")?;
    let mut server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("go"))?;
    let _reply = home.model.asked()?.begin("one ")?;
    window.hears("one")?;
    server.0.kill()?;
    server.0.wait()?;

    let _server = home.server()?;
    let mut window = home.window()?;
    let (said, standing) = open(&mut window, "s-1")?;
    assert_eq!((said.as_str(), standing.turn_ms), ("> go\none ", None));
    window.tell("s-1", SessionAction::Retry)?;
    home.model.asked()?.begin("one two")?.end("")?;
    window.hears("one two")
}

#[test]
fn it_can_be_looked_at_and_stopped() -> Fallible {
    let home = Home::new("stop")?;
    assert!(home.run(&["server"])?.contains("the background server is not running"));
    let mut server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("count the files"))?;
    let _reply = home.model.asked()?.begin("one")?;
    window.hears("one")?;
    let status = home.run(&["server"])?;
    assert!(
        status.contains("working") && status.contains("count the files"),
        "{status}"
    );
    assert_eq!(home.run(&["server", "stop"])?, "stopped\n");
    assert!(window.word()?["Bye"]["next"].is_null());
    window.close()?;
    server.ends()?;
    Ok(())
}

#[test]
fn a_server_that_is_stopped_starts_nothing_new() -> Fallible {
    let home = Home::new("halt")?;
    let mut server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("first"))?;
    let _reply = home.model.asked()?.begin("a")?;
    window.hears("a")?;
    window.tell("s-1", SessionAction::Queue("second".to_owned()))?;
    window.until(|update| matches!(update, UiUpdate::Queue(..)).then_some(()))?;
    home.run(&["server", "stop"])?;
    server.ends()?;

    let _server = home.server()?;
    let mut window = home.window()?;
    let (said, standing) = open(&mut window, "s-1")?;
    assert_eq!(said, "> first\na");
    assert_eq!(standing.queue, ["second"]);
    Ok(())
}

#[test]
fn stopping_everything_leaves_nothing_to_go_on_with() -> Fallible {
    let home = Home::new("all")?;
    let mut server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("first"))?;
    let _reply = home.model.asked()?.begin("a")?;
    window.hears("a")?;
    window.tell("s-1", SessionAction::Compact)?;
    window.tell("s-1", SessionAction::Queue("second".to_owned()))?;
    window.until(|update| matches!(update, UiUpdate::Queue(..)).then_some(()))?;
    window.tell("s-1", SessionAction::StopAll)?;
    window.act(&UiAction::Draft("s-1".to_owned(), "second".to_owned()))?;
    window.close()?;
    server.ends()?;
    assert!(home.model.asked_nothing());

    let _server = home.server()?;
    let mut window = home.window()?;
    let first = window.until(|update| match update {
        UiUpdate::Left(ids) => Some(ids),
        UiUpdate::Sessions(_) => Some(Vec::new()),
        _ => None,
    })?;
    assert!(first.is_empty(), "it was stopped, so it does not open by itself");
    let (said, standing) = open(&mut window, "s-1")?;
    assert_eq!(said, "> first\na");
    assert_eq!((standing.queue.len(), standing.draft.as_str()), (0, "second"));
    Ok(())
}

#[test]
fn print_mode_needs_no_server() -> Fallible {
    let home = Home::new("print")?;
    let printing = home.ez(&["-p", "hello"]).stdout(Stdio::piped()).spawn()?;
    home.model.asked()?.begin("hi ")?.end("there")?;
    let printed = printing.wait_with_output()?;
    assert_eq!(String::from_utf8(printed.stdout)?, "hi there\n");
    assert!(!home.socket().exists());
    Ok(())
}
#[test]
fn an_image_goes_to_the_model_and_not_to_the_windows() -> Fallible {
    let home = Home::new("image")?;
    std::fs::write(home.work().join("a.png"), b"\x89PNG")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    window.tell("s-1", prompt("what is in @a.png?"))?;
    let images = |events: Vec<Event>| {
        events.into_iter().find_map(|event| match event {
            Event::MessageUser { images, .. } => Some(images.len()),
            _ => None,
        })
    };
    let live = window.until(|update| match update {
        UiUpdate::Event(event) => images(vec![event]),
        _ => None,
    })?;
    let reply = home.model.asked()?;
    assert!(reply.body.contains("data:image/png;base64,iVBORw=="));
    reply.begin("")?.end("A cat.")?;
    window.hears("A cat.")?;

    let mut other = home.window()?;
    other.act(&UiAction::Open("s-1".to_owned()))?;
    let replayed = other.until(|update| match update {
        UiUpdate::Replay { events, .. } => images(events),
        _ => None,
    })?;
    assert_eq!((live, replayed), (0, 0));
    Ok(())
}
