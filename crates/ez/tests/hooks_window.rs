//! The hooks of a folder, as a window lists and changes them.
#![cfg(unix)]

#[allow(dead_code)]
#[path = "server/support.rs"]
mod support;

use ez_protocol::{
    Hook, HookGroup, Hooks, HooksAnswer, HooksAsk, HooksHere, ProjectHooks, SessionAction, Setting, UiAction, UiUpdate,
};
use serde_json::json;
use support::{Fallible, Home, Window};

/// Hooks that leave a file before each tool.
fn leaves(file: &str) -> Hooks {
    let hook = Hook {
        command: format!("touch {file}"),
        ..Hook::default()
    };
    let group = HookGroup {
        hooks: vec![hook],
        ..HookGroup::default()
    };
    Hooks {
        pre_tool_use: vec![group],
        ..Hooks::default()
    }
}

fn bring(home: &Home, hooks: &Hooks) -> Fallible {
    std::fs::create_dir_all(home.work().join(".ez"))?;
    let file = json!({ "hooks": hooks });
    Ok(std::fs::write(home.work().join(".ez/config.jsonc"), file.to_string())?)
}

fn ask(home: &Home, window: &mut Window, ask: HooksAsk) -> Fallible<HooksHere> {
    window.act(&UiAction::Hooks(home.work(), ask))?;
    window.until(|news| match news {
        UiUpdate::Hooks(_, here) => Some(*here),
        _ => None,
    })
}

/// A turn in which the model runs one command.
fn turn(home: &Home, window: &mut Window) -> Fallible {
    window.tell("s-1", SessionAction::Prompt("hi".to_owned()))?;
    home.model.asked()?.call("read", &json!({ "path": "a.txt" }))?;
    home.model.asked()?.begin("ok")?.end("")?;
    window.until(|news| matches!(news, UiUpdate::Doing(all) if all.iter().all(|one| !one.at_work)).then_some(()))
}

#[test]
fn a_yes_counts_only_for_the_hooks_that_were_shown() -> Fallible {
    let home = Home::new("hooks-yes")?;
    bring(&home, &leaves("one"))?;
    let _server = home.server()?;
    let mut window = home.window()?;
    let here = ask(&home, &mut window, HooksAsk::List)?;
    let project = |file, answer| {
        Some(ProjectHooks {
            hooks: leaves(file),
            answer,
        })
    };
    assert_eq!(here.project, project("one", HooksAnswer::None));

    bring(&home, &leaves("two"))?;
    let here = ask(&home, &mut window, HooksAsk::Allow(leaves("one")))?;
    assert_eq!(here.project, project("two", HooksAnswer::None));
    assert_eq!(
        here.problem.as_deref(),
        Some("the project has changed its hooks since you looked")
    );
    turn(&home, &mut window)?;
    assert!(!home.work().join("two").exists());

    let here = ask(&home, &mut window, HooksAsk::Allow(leaves("two")))?;
    assert_eq!((here.project, here.problem), (project("two", HooksAnswer::Yes), None));
    turn(&home, &mut window)?;
    assert!(home.work().join("two").exists());

    bring(&home, &leaves("three"))?;
    let here = ask(&home, &mut window, HooksAsk::List)?;
    assert_eq!(here.project, project("three", HooksAnswer::ToOthers));
    let here = ask(&home, &mut window, HooksAsk::Forget)?;
    assert_eq!(here.project, project("three", HooksAnswer::None));
    Ok(())
}

#[test]
fn a_window_changes_the_users_own_hooks_and_open_sessions_follow() -> Fallible {
    let home = Home::new("hooks-own")?;
    let file = home.root.join("config/ezcode/config.jsonc");
    let before = std::fs::read_to_string(&file)?.replacen('{', "{ // mine\n", 1);
    std::fs::write(&file, before)?;
    let _server = home.server()?;
    let mut window = home.window()?;
    let mark = home.work().join("mark");
    turn(&home, &mut window)?;
    assert!(!mark.exists());

    window.act(&UiAction::Save(vec![Setting::Hooks(leaves("mark"))]))?;
    assert_eq!(ask(&home, &mut window, HooksAsk::List)?.own, leaves("mark"));
    turn(&home, &mut window)?;
    assert!(mark.exists());

    std::fs::remove_file(&mark)?;
    window.act(&UiAction::Save(vec![Setting::Hooks(Hooks::default())]))?;
    assert!(ask(&home, &mut window, HooksAsk::List)?.own.is_empty());
    turn(&home, &mut window)?;
    assert!(!mark.exists());
    let after = std::fs::read_to_string(&file)?;
    assert!(after.starts_with("{ // mine\n") && !after.contains("touch"), "{after}");
    Ok(())
}
