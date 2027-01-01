//! Plan mode in a terminal: a plan is written, put away, shown again and built.

use serde_json::json;

use crate::screen::{Terminal, this};
use crate::support::{Fallible, Home};

#[test]
fn a_plan_is_put_away_shown_again_and_built() -> Fallible {
    let home = Home::new("plan")?;
    let note = home.work().join("note.txt");
    let mut terminal = Terminal::open(&home, this())?;
    terminal.send("/plan")?;
    terminal.shows("Plan ? scripted")?;
    terminal.send("leave a note")?;
    let asked = home.model.asked()?;
    assert!(asked.body.contains("Plan mode is on"), "{}", asked.body);
    let steps = json!([{ "text": "Write the note", "file": "note.txt" }, { "text": "Read it again" }]);
    let plan = json!({ "say": "There is no note yet.", "steps": steps, "check": "cat note.txt" });
    asked.call("plan", &plan)?;
    terminal.shows("nothing changed yet")?;
    terminal.press("\u{1b}")?;
    terminal.shows("plan put away, nothing was changed")?;
    terminal.click("show")?;
    terminal.shows("nothing changed yet")?;
    assert!(!note.exists() && home.model.asked_nothing());

    terminal.send("y")?;
    terminal.shows("todo  0 of 2")?;
    terminal.shows("Build ? scripted")?;
    let asked = home.model.asked()?;
    for said in ["Build the plan.", "Plan mode is off", "1. Write the note (note.txt)"] {
        assert!(asked.body.contains(said), "{said}: {}", asked.body);
    }
    asked.call("write", &json!({ "path": "note.txt", "content": "hello" }))?;
    home.model.asked()?.begin("The note ")?.end("is there.")?;
    terminal.shows("is there.")?;
    assert_eq!(std::fs::read_to_string(&note)?, "hello");
    terminal.close()?;

    let session = std::fs::read_dir(home.root.join("state/ezcode/sessions"))?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .find(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .and_then(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        .ok_or("no session")?;
    let mut terminal = Terminal::open_with(&home, this(), &["-r", &session], &[], "accepted")?;
    terminal.shows("todo  0 of 2")?;
    terminal.close()
}
