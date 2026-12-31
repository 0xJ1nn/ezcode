//! A provider without an address, or with one where nothing answers: what waits for it, and what does not.

use std::net::TcpListener;

use ez_protocol::{KeyCheck, ModelId, SessionAction, Setting, UiAction, UiUpdate};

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
fn a_provider_that_does_not_answer_does_not_hold_up_the_goodbye() -> Fallible {
    let home = Home::new("silent")?;
    // Connecting works, and then nothing is ever said.
    let silent = TcpListener::bind("127.0.0.1:0")?;
    let mut config = home.config();
    config.providers.insert(
        "silent".to_owned(),
        ez_protocol::ProviderConfig {
            base_url: Some(format!("http://{}/v1", silent.local_addr()?)),
            ..ez_protocol::ProviderConfig::default()
        },
    );
    std::fs::write(
        home.root.join("config/ezcode/config.jsonc"),
        serde_json::to_vec(&config)?,
    )?;
    let _server = home.server()?;
    let window = home.window_with(&config)?;
    let _asked = silent.accept()?;
    assert_eq!(home.run(&["server", "stop"])?, "stopped\n");
    while window.word()?.get("Bye").is_none() {}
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
fn a_window_can_ask_whether_a_key_works_before_it_is_saved() -> Fallible {
    let home = Home::new("key-asked")?;
    let _server = home.server()?;
    let mut window = home.window()?;
    let ask = |number, address: &str| UiAction::CheckKey {
        number,
        provider: "acme".to_owned(),
        address: Some(address.to_owned()),
        key: "sk-test".to_owned(),
    };
    window.act(&ask(1, "http://models.example/v1"))?;
    let said = window.until(|update| match update {
        UiUpdate::KeyChecked(1, said) => Some(said),
        _ => None,
    })?;
    assert!(matches!(said, KeyCheck::Unknown(why) if why.contains("plain http")));
    window.act(&ask(2, "http://127.0.0.1:9/v1"))?;
    let said = window.until(|update| match update {
        UiUpdate::KeyChecked(2, said) => Some(said),
        _ => None,
    })?;
    assert!(matches!(said, KeyCheck::Unknown(why) if !why.contains("sk-test")));
    Ok(())
}

#[test]
fn a_new_address_is_kept_in_the_settings_the_window_hears() -> Fallible {
    let home = Home::new("address-heard")?;
    let _server = home.server()?;
    let mut window = home.window_without_files()?;
    window.act(&UiAction::Save(vec![Setting::ProviderBaseUrl {
        provider: "mylab".to_owned(),
        base_url: home.model.address.clone(),
    }]))?;
    window.until(|update| match update {
        UiUpdate::Settings(cfg)
            if cfg.providers.get("mylab").and_then(|entry| entry.base_url.as_deref())
                == Some(home.model.address.as_str()) =>
        {
            Some(())
        }
        _ => None,
    })?;
    Ok(())
}
