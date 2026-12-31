//! The skills of a folder, as a window lists them and installs others from a repository on this computer.
#![cfg(unix)]

#[allow(dead_code)]
#[path = "server/support.rs"]
mod support;

use std::path::Path;
use std::process::Command;

use ez_protocol::{SkillRow, SkillsAsk, SkillsNews, SkillsOf, UiAction, UiUpdate};
use support::{Fallible, Home, Window};

const TIDY: &str = "---\nname: tidy\ndescription: Tidy up.\n---\nTidy.\n";

fn git(repo: &Path, arguments: &[&str]) -> Fallible {
    let known = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
    ];
    let done = Command::new("git")
        .args(known)
        .args(arguments)
        .current_dir(repo)
        .output()?;
    assert!(done.status.success(), "{done:?}");
    Ok(())
}

/// Writes the files of the skill in the repository and commits them.
fn commit(repo: &Path, says: &str) -> Fallible {
    let skill = repo.join("skills/tidy");
    std::fs::create_dir_all(&skill)?;
    std::fs::write(skill.join("SKILL.md"), TIDY)?;
    std::fs::write(skill.join("run.sh"), says)?;
    git(repo, &["add", "--all"])?;
    git(repo, &["commit", "--quiet", "-m", "x"])
}

fn ask(home: &Home, window: &mut Window, ask: SkillsAsk) -> Fallible<SkillsNews> {
    window.act(&UiAction::Skills(home.work(), ask))?;
    next(window)
}

fn next(window: &Window) -> Fallible<SkillsNews> {
    window.until(|news| match news {
        UiUpdate::SkillsOf(_, news) => Some(news),
        _ => None,
    })
}

fn listed(news: SkillsNews) -> Fallible<Vec<SkillRow>> {
    match news {
        SkillsNews::List(rows) => Ok(rows),
        other => Err(format!("{other:?}").into()),
    }
}

#[test]
fn a_window_installs_what_it_was_shown_then_updates_and_removes_it() -> Fallible {
    let home = Home::new("skills-window")?;
    let repo = home.root.join("repo");
    std::fs::create_dir(&repo)?;
    git(&repo, &["init", "--quiet", "--template=", "-b", "main"])?;
    commit(&repo, "echo 1\n")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    let tidy = || "tidy".to_owned();
    assert_eq!(ask(&home, &mut window, SkillsAsk::List)?, SkillsNews::List(Vec::new()));
    let too_early = ask(&home, &mut window, SkillsAsk::Add(vec![tidy()]))?;
    assert_eq!(
        too_early,
        SkillsNews::Failed("look into the repository first".to_owned())
    );

    let SkillsNews::Found { skills, .. } = ask(&home, &mut window, SkillsAsk::Fetch(repo.display().to_string()))?
    else {
        return Err("nothing was found".into());
    };
    assert_eq!((skills.len(), skills[0].files.len()), (1, 2));
    let read = |file: &str| SkillsAsk::Read {
        of: SkillsOf::Repository,
        name: tidy(),
        file: Some(file.to_owned()),
    };
    let shown = ask(&home, &mut window, read("run.sh"))?;
    assert!(
        matches!(&shown, SkillsNews::Text { text, .. } if text == "echo 1\n"),
        "{shown:?}"
    );
    let outside = ask(&home, &mut window, read("../../../secret"))?;
    assert!(matches!(outside, SkillsNews::Failed(_)), "{outside:?}");

    // The repository moves on, and the user still gets what they have read.
    commit(&repo, "echo 2\n")?;
    window.act(&UiAction::Skills(home.work(), SkillsAsk::Add(vec![tidy()])))?;
    window.until(|news| match news {
        UiUpdate::Skills(None, all) => all.iter().any(|(name, _)| name == "/tidy").then_some(()),
        _ => None,
    })?;
    let rows = listed(next(&window)?)?;
    let script = rows[0].path.join("run.sh");
    assert_eq!(std::fs::read_to_string(&script)?, "echo 1\n");
    assert!(rows[0].origin.as_ref().is_some_and(|origin| !origin.is_changed));

    std::fs::write(&script, "echo mine\n")?;
    let news = ask(&home, &mut window, SkillsAsk::Compare(tidy()))?;
    let SkillsNews::Difference { text, is_changed, .. } = news else {
        return Err(format!("{news:?}").into());
    };
    assert!(is_changed && text.contains("+echo 2"), "{text}");
    listed(ask(&home, &mut window, SkillsAsk::Update(tidy()))?)?;
    assert_eq!(std::fs::read_to_string(&script)?, "echo 2\n");
    assert!(listed(ask(&home, &mut window, SkillsAsk::Remove(tidy()))?)?.is_empty());
    assert!(!script.exists());
    Ok(())
}
