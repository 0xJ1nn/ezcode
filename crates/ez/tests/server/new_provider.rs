//! A provider without an address: what waits for it, and what happens when it gets one.

use ez_core::Setting;
use ez_protocol::ModelId;
use ez_tui::{SessionAction, UiAction, UiUpdate};

use crate::support::{Fallible, Home};
use crate::{left, prompt};

#[test]
fn a_new_address_reaches_the_sessions_that_are_already_open() -> Fallible {
    let home = Home::new("address")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    let model = ModelId {
        provider: "mylab".to_owned(),
        id: "scripted".to_owned(),
    };
    window.tell("s-1", SessionAction::SwitchModel(model))?;
    window.tell("s-1", prompt("too early"))?;
    window.until(|update| match update {
        UiUpdate::NoKey { provider, message, .. } => {
            (provider == "mylab" && message.contains("where mylab is")).then_some(())
        }
        _ => None,
    })?;
    let address = Setting::ProviderBaseUrl {
        provider: "mylab".to_owned(),
        base_url: home.model.address.clone(),
    };
    window.act(&UiAction::Save(vec![address]))?;
    window.tell("s-1", prompt("now"))?;
    home.model.asked()?.begin("from mylab")?.end("")?;
    window.hears("from mylab")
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
