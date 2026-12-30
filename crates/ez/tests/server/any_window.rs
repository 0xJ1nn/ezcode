//! A window that has no engine in it: it reads no files and learns everything from the server.

use ez_protocol::{Doing, Look, PermissionMode, SessionAction, Setting, UiAction, UiUpdate};

use crate::prompt;
use crate::support::{Fallible, Home, Window};

fn doing(window: &Window, wanted: impl Fn(&[Doing]) -> bool) -> Fallible {
    window.until(|update| match update {
        UiUpdate::Doing(all) => wanted(&all).then_some(()),
        _ => None,
    })
}

#[test]
fn it_gets_the_settings_of_the_files_and_of_every_change() -> Fallible {
    let home = Home::new("any-settings")?;
    let _server = home.server()?;
    let mut window = home.window_without_files()?;
    let settings = |update| match update {
        UiUpdate::Settings(config) => Some(config),
        _ => None,
    };
    let first = window.until(settings)?;
    assert_eq!((first.provider.as_str(), first.model.as_str()), ("lab", "scripted"));

    window.act(&UiAction::Save(vec![Setting::Look(Look::Paper)]))?;
    let next = window.until(settings)?;
    assert_eq!((next.look, next.provider.as_str()), (Look::Paper, "lab"));
    let file = std::fs::read_to_string(home.root.join("config/ezcode/config.jsonc"))?;
    assert!(file.contains("paper") && file.contains("scripted"), "{file}");
    Ok(())
}

#[test]
fn settings_that_cannot_be_read_are_reported_and_stay() -> Fallible {
    let home = Home::new("any-broken")?;
    let file = home.root.join("config/ezcode/config.jsonc");
    std::fs::write(&file, "{ \"model\": 7 }")?;
    let _server = home.server()?;
    let window = home.window_without_files()?;
    let (text, sub) = window.until(|update| match update {
        UiUpdate::Toast { text, sub, error: true } => Some((text, sub)),
        _ => None,
    })?;
    assert_eq!(text, "cannot read the settings");
    assert!(sub.is_some_and(|sub| sub.contains("config.jsonc")));
    assert_eq!(std::fs::read_to_string(file)?, "{ \"model\": 7 }");
    Ok(())
}

#[test]
fn a_session_begins_in_the_folder_it_is_given() -> Fallible {
    let home = Home::new("any-folder")?;
    let other = home.root.join("other");
    std::fs::create_dir_all(&other)?;
    let _server = home.server()?;
    let mut window = home.window_without_files()?;
    window.act(&UiAction::Begin("s-1".to_owned(), other.clone()))?;
    window.tell("s-1", prompt("hello"))?;
    window.tell("s-2", prompt("hello"))?;
    let (one, two) = (home.model.asked()?, home.model.asked()?);
    let works_in = |folder: &std::path::Path| {
        let folder = format!("working inside {}", folder.display());
        one.body.contains(&folder) || two.body.contains(&folder)
    };
    assert!(works_in(&other) && works_in(&home.work()));
    Ok(())
}

#[test]
fn it_hears_of_work_and_questions_in_sessions_it_does_not_show() -> Fallible {
    let home = Home::new("any-doing")?;
    let _server = home.server()?;
    let mut shows = home.window()?;
    let watches = home.window_without_files()?;
    shows.tell("s-1", SessionAction::SetMode(PermissionMode::Ask))?;
    shows.tell("s-1", prompt("make a file"))?;
    doing(&watches, |all| {
        all.iter().any(|one| one.id == "s-1" && one.at_work && !one.asks)
    })?;
    home.model.asked()?.run("touch made")?;
    doing(&watches, |all| all.iter().any(|one| one.asks))?;
    let number = shows.until(|update| match update {
        UiUpdate::Ask(_, ask) => Some(ask.number),
        _ => None,
    })?;
    shows.tell("s-1", SessionAction::Approve(number, ez_protocol::ApprovalReply::Deny))?;
    doing(&watches, |all| all.iter().any(|one| one.at_work && !one.asks))?;
    home.model.asked()?.begin("Then")?.end(" not.")?;
    doing(&watches, |all| all.iter().all(|one| !one.at_work))?;
    Ok(())
}

#[test]
fn looking_something_up_is_not_work() -> Fallible {
    let home = Home::new("any-look-up")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    let seen = std::cell::RefCell::new(Vec::new());
    let works = |update: &UiUpdate| {
        if let UiUpdate::Doing(all) = update {
            seen.borrow_mut().push(all.iter().any(|one| one.at_work));
        }
    };
    window.tell("s-1", prompt("hello"))?;
    home.model.asked()?.begin("Hello")?.end(".")?;
    window.until(|update| {
        works(&update);
        (seen.borrow().ends_with(&[true, false])).then_some(())
    })?;
    // Twice, so that the first of them is over for the server when the second is answered.
    for _ in 0..2 {
        window.tell("s-1", SessionAction::ReadSpend)?;
        window.until(|update| {
            works(&update);
            matches!(update, UiUpdate::Spend(..)).then_some(())
        })?;
    }
    window.tell("s-1", prompt("again"))?;
    home.model.asked()?.begin("Hello")?.end(" again.")?;
    window.until(|update| {
        works(&update);
        (seen.borrow().iter().filter(|works| **works).count() > 1 && seen.borrow().ends_with(&[false])).then_some(())
    })?;
    assert_eq!(*seen.borrow(), [false, true, false, true, false]);
    Ok(())
}

#[test]
fn it_is_told_which_providers_can_be_used_and_never_a_key() -> Fallible {
    let home = Home::new("any-usable")?;
    let _server = home.server()?;
    let window = home.window_without_files()?;
    let usable = |update| match update {
        UiUpdate::Usable(names) => Some(names),
        _ => None,
    };
    assert_eq!(window.until(usable)?, ["lab"], "the one in the settings");

    // Another window saves a key, and says so.
    let saved = home.root.join("state/ezcode/saved-keys");
    std::fs::create_dir_all(saved.parent().ok_or("no folder")?)?;
    std::fs::write(saved, "groq\n")?;
    home.window()?.act(&UiAction::RerunDoctor)?;
    let has_both = |update| usable(update).filter(|names| names.len() > 1);
    assert_eq!(window.until(has_both)?, ["groq", "lab"]);
    Ok(())
}
