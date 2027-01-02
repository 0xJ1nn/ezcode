//! Every line a window and the server send each other, as it is on the socket.
//!
//! A line that changes here changes the format: raise `WIRE` with it.

use std::fmt::Debug;

use ez_protocol::{Hello, KeyCheck, News, SessionAction, UiAction, UiUpdate, WIRE, Wants, Welcome, line};
use serde::Serialize;
use serde::de::DeserializeOwned;

type Checked<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn same<T: Serialize + DeserializeOwned + Debug>(text: &str) -> Checked<T> {
    let value: T = serde_json::from_str(text).map_err(|error| format!("{text}: {error}"))?;
    assert_eq!(String::from_utf8(line(&value)?)?, format!("{text}\n"));
    Ok(value)
}

#[test]
fn the_greeting() -> Checked {
    assert_eq!(WIRE, 30);
    let hello: Hello = same(r#"{"wire":11,"program":"/bin/ez","stamp":7,"wants":"window"}"#)?;
    assert_eq!(hello.wants, Wants::Window);
    same::<Wants>(r#""status""#)?;
    same::<Wants>(r#""stop""#)?;
    same::<Wants>(r#""pair""#)?;
    same::<Welcome>(r#"{"wire":10,"version":"0.2.0","pid":12}"#)?;
    Ok(())
}

const ACTIONS: [&str; 22] = [
    r#"{"Session":["s-1","Cancel"]}"#,
    r#"{"Open":"s-1"}"#,
    r#"{"Close":"s-1"}"#,
    r#"{"Draft":["s-1","half a tho"]}"#,
    r#"{"Save":[{"Mouse":true},{"Look":"void"},{"Model":{"provider":"acme","id":"m1"}},{"McpServer":{"name":"issues","server":{"command":"issues"}}}]}"#,
    r#"{"SaveKey":{"provider":"acme","key":"k"}}"#,
    r#"{"CheckKey":{"number":1,"provider":"acme","address":null,"key":"k"}}"#,
    r#"{"OpenPage":"https://acme.test"}"#,
    r#"{"ForkSession":"s-1"}"#,
    r#"{"DeleteSession":"s-1"}"#,
    r#"{"Copy":"text"}"#,
    r#""PasteImage""#,
    r#""RerunDoctor""#,
    r#"{"Begin":["s-1","/work"]}"#,
    r#"{"Mcp":["/work",{"Look":"issues"}]}"#,
    r#"{"Hooks":["/work",{"Allow":{"Stop":[{"hooks":[{"type":"command","command":"make"}]}]}}]}"#,
    r#"{"Skills":["/work",{"Read":{"of":"Repository","name":"tidy","file":null}}]}"#,
    r#"{"OAuthLogin":{"provider":"openai"}}"#,
    r#""RefreshModels""#,
    r#"{"Crew":["/work","List"]}"#,
    r#"{"Looks":["/work","List"]}"#,
    r#"{"Widgets":["/work",{"Load":{"signals":{"has_changes":true,"has_plan":false,"tests_ran":false,"has_local_server":false,"has_pull_request":false,"has_active_crew":false},"dismissed":[]}}]}"#,
];

/// Its place in [`ACTIONS`]. A new action does not compile until it has one.
fn action_place(action: &UiAction) -> usize {
    match action {
        UiAction::Session(..) => 0,
        UiAction::Open(_) => 1,
        UiAction::Close(_) => 2,
        UiAction::Draft(..) => 3,
        UiAction::Save(_) => 4,
        UiAction::SaveKey { .. } => 5,
        UiAction::CheckKey { .. } => 6,
        UiAction::OpenPage(_) => 7,
        UiAction::ForkSession(_) => 8,
        UiAction::DeleteSession(_) => 9,
        UiAction::Copy(_) => 10,
        UiAction::PasteImage => 11,
        UiAction::RerunDoctor => 12,
        UiAction::Begin(..) => 13,
        UiAction::Mcp(..) => 14,
        UiAction::Hooks(..) => 15,
        UiAction::Skills(..) => 16,
        UiAction::OAuthLogin { .. } => 17,
        UiAction::RefreshModels => 18,
        UiAction::Crew(..) => 19,
        UiAction::Looks(..) => 20,
        UiAction::Widgets(..) => 21,
    }
}

#[test]
fn what_a_window_asks() -> Checked {
    for (place, text) in ACTIONS.into_iter().enumerate() {
        assert_eq!(action_place(&same(text)?), place, "{text}");
    }
    Ok(())
}

const SESSION: [&str; 26] = [
    r#"{"Prompt":"hi"}"#,
    r#"{"Steer":"hi"}"#,
    r#"{"SteerNow":"hi"}"#,
    r#"{"Queue":"hi"}"#,
    r#"{"Unqueue":"hi"}"#,
    r#"{"Run":"ls"}"#,
    r#""ListFiles""#,
    r#"{"Approve":[3,{"Reply":"use make"}]}"#,
    r#""Retry""#,
    r#""Cancel""#,
    r#""StopAll""#,
    r#""ListChanges""#,
    r#""ListRewind""#,
    r#"{"RewindTo":2}"#,
    r#"{"SwitchModel":{"provider":"acme","id":"m1"}}"#,
    r#"{"SetMode":"build"}"#,
    r#"{"SetSandbox":true}"#,
    r#"{"SetEffort":"high"}"#,
    r#""Compact""#,
    r#"{"BuildPlan":"c-1"}"#,
    r#"{"PutPlanAway":"c-1"}"#,
    r#"{"ShowPlan":"c-1"}"#,
    r#""TryNow""#,
    r#""ListCommits""#,
    r#"{"EditPlan":["c-1",{"say":"why","steps":[{"text":"go"}],"check":"go test"}]}"#,
    r#""ReadSpend""#,
];

/// Its place in [`SESSION`]. A new action does not compile until it has one.
fn session_place(action: &SessionAction) -> usize {
    match action {
        SessionAction::Prompt(_) => 0,
        SessionAction::Steer(_) => 1,
        SessionAction::SteerNow(_) => 2,
        SessionAction::Queue(_) => 3,
        SessionAction::Unqueue(_) => 4,
        SessionAction::Run(_) => 5,
        SessionAction::ListFiles => 6,
        SessionAction::Approve(..) => 7,
        SessionAction::Retry => 8,
        SessionAction::Cancel => 9,
        SessionAction::StopAll => 10,
        SessionAction::ListChanges => 11,
        SessionAction::ListRewind => 12,
        SessionAction::RewindTo(_) => 13,
        SessionAction::SwitchModel(_) => 14,
        SessionAction::SetMode(_) => 15,
        SessionAction::SetSandbox(_) => 16,
        SessionAction::SetEffort(_) => 17,
        SessionAction::Compact => 18,
        SessionAction::BuildPlan(_) => 19,
        SessionAction::PutPlanAway(_) => 20,
        SessionAction::ShowPlan(_) => 21,
        SessionAction::TryNow => 22,
        SessionAction::ListCommits => 23,
        SessionAction::EditPlan(..) => 24,
        SessionAction::ReadSpend => 25,
    }
}

#[test]
fn what_a_window_asks_of_a_session() -> Checked {
    for (place, text) in SESSION.into_iter().enumerate() {
        assert_eq!(session_place(&same(text)?), place, "{text}");
    }
    Ok(())
}

const UPDATES: [&str; 34] = [
    r#"{"Event":{"type":"files.changed","session_id":"s-1","files":[]}}"#,
    r#"{"Ask":["s-1",{"number":1,"question":{"verb":"run","target":"ls","detail":[],"untrusted":false},"open":false}]}"#,
    r#"{"Answered":"s-1"}"#,
    r#"{"Queue":["s-1",["next"]]}"#,
    r#"{"Mode":["s-1","ask"]}"#,
    r#"{"Left":["s-1"]}"#,
    r#"{"Notice":["s-1","text"]}"#,
    r#"{"CloseTab":"s-1"}"#,
    r#"{"Changes":["s-1",[]]}"#,
    r#"{"ProjectFiles":["s-1",["a.rs"]]}"#,
    r#"{"Skills":[null,[["/tidy","Tidies up"]]]}"#,
    r#"{"GiveBack":["s-1","text"]}"#,
    r#"{"NoKey":{"session_id":"s-1","provider":"acme","message":"no key"}}"#,
    r#"{"Forked":"s-2"}"#,
    r#"{"Branch":["s-1",null]}"#,
    r#"{"RewindPoints":["s-1",[{"turn":1,"label":"go","files":[["a.rs",{"Undone":{"added":2,"removed":1}}],["b.rs","Kept"]]}]]}"#,
    r#"{"Replay":{"session_id":"s-1","events":[],"standing":{"turn_ms":null,"ask":null,"queue":[],"mode":"build","draft":""}}}"#,
    r#"{"Sessions":[{"id":"s-1","title":"go","folder":"/work","model":"acme/m1","turns":1,"active_at":7}]}"#,
    r#"{"Models":{"entries":{},"providers":{},"is_listed":false,"checked_at":null}}"#,
    r#"{"Toast":{"text":"saved","sub":null,"error":false}}"#,
    r#"{"Doing":[{"id":"s-1","asks":false,"at_work":true}]}"#,
    r#"{"Usable":["acme"]}"#,
    r#"{"KeyChecked":[1,"Works"]}"#,
    r#"{"KeyChecked":[1,{"Refused":401}]}"#,
    r#"{"KeySaved":{"provider":"acme","failed":null}}"#,
    r#"{"NoModelList":"no connection"}"#,
    r#"{"Commits":["s-1",{"per_day":[0,2],"last":[{"subject":"go","when":"14:13"}]}]}"#,
    r#"{"Spend":["s-1",{"session":{"micro_usd":420000,"partly":false},"days":[{"micro_usd":0,"partly":true}]}]}"#,
    r#"{"Mcp":["/work",{"List":{"servers":[{"name":"issues","source":"user","reached":"npx issues","given":["KEY"],"status":{"Ready":{"tools":2}}}],"problems":[]}}]}"#,
    r#"{"Hooks":["/work",{"own":{},"project":{"hooks":{},"answer":"ToOthers"},"problem":null}]}"#,
    r#"{"SkillsOf":["/work",{"List":[{"name":"tidy","description":"Tidies up","path":"/skills/tidy","origin":{"address":"acme/skills","commit":"4f1c9e2","is_changed":false}}]}]}"#,
    r#"{"Crew":["/work",{"List":{"members":[],"roles":[],"chats":[],"meetings":[],"problems":[]}}]}"#,
    r#"{"Looks":["/work",{"List":{"packs":[],"problems":[]}}]}"#,
    r#"{"Widgets":["/work",{"Loaded":{"selected_builtins":["changes"],"custom":[],"problems":[]}}]}"#,
];

/// Its place in [`UPDATES`]. A new update does not compile until it has one.
fn update_place(update: &UiUpdate) -> usize {
    match update {
        UiUpdate::Event(_) => 0,
        UiUpdate::Ask(..) => 1,
        UiUpdate::Answered(_) => 2,
        UiUpdate::Queue(..) => 3,
        UiUpdate::Mode(..) => 4,
        UiUpdate::Left(_) => 5,
        UiUpdate::Notice(..) => 6,
        UiUpdate::CloseTab(_) => 7,
        UiUpdate::Changes(..) => 8,
        UiUpdate::ProjectFiles(..) => 9,
        UiUpdate::Skills(..) => 10,
        UiUpdate::GiveBack(..) => 11,
        UiUpdate::NoKey { .. } => 12,
        UiUpdate::Forked(_) => 13,
        UiUpdate::Branch(..) => 14,
        UiUpdate::RewindPoints(..) => 15,
        UiUpdate::Replay { .. } => 16,
        UiUpdate::Sessions(_) => 17,
        UiUpdate::Models(_) => 18,
        UiUpdate::Toast { .. } => 19,
        UiUpdate::Doing(_) => 20,
        UiUpdate::Usable(_) => 21,
        UiUpdate::KeyChecked(_, KeyCheck::Works) => 22,
        UiUpdate::KeyChecked(..) => 23,
        UiUpdate::KeySaved { .. } => 24,
        UiUpdate::NoModelList(_) => 25,
        UiUpdate::Commits(..) => 26,
        UiUpdate::Spend(..) => 27,
        UiUpdate::Mcp(..) => 28,
        UiUpdate::Hooks(..) => 29,
        UiUpdate::SkillsOf(..) => 30,
        UiUpdate::Crew(..) => 31,
        UiUpdate::Looks(..) => 32,
        UiUpdate::Widgets(..) => 33,
        // The whole config, which has its own tests.
        UiUpdate::Settings(_) => 28,
    }
}

#[test]
fn what_the_server_tells() -> Checked {
    for (place, text) in UPDATES.into_iter().enumerate() {
        assert_eq!(update_place(&same(text)?), place, "{text}");
        let news: News = same(&format!(r#"{{"Update":{text}}}"#))?;
        assert!(matches!(news, News::Update(_)));
    }
    same::<News>(r#"{"Bye":{"next":"/new/ez"}}"#)?;
    same::<News>(r#"{"Late":{"Open":"s-1"}}"#)?;
    Ok(())
}

#[test]
fn what_nobody_says_is_refused() {
    assert!(serde_json::from_str::<UiAction>(r#""Explode""#).is_err());
    assert!(serde_json::from_str::<UiUpdate>(r#"{"Mode":["s-1","reckless"]}"#).is_err());
    assert!(serde_json::from_str::<Hello>(r#"{"wire":10}"#).is_err());
}
