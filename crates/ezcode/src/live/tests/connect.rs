use ez_protocol::{Config, Event, KeyCheck, SessionAction, Setting, UiAction, UiUpdate};

use super::{Fallible, Test, opened};
use crate::connect::{NoModels, Said};
use crate::over::Over;
use crate::session::Part;

fn types_into(test: &mut Test, field: &str, words: &str) {
    test.window.click(field);
    for letter in words.chars() {
        test.window
            .key(rune::KeyEvent::from(rune::Key::Text(letter.to_string())));
        test.window.frame(1.0 / 60.0);
    }
}

fn number(asked: &[UiAction]) -> Option<u64> {
    asked.iter().find_map(|action| match action {
        UiAction::CheckKey { number, .. } => Some(*number),
        _ => None,
    })
}

fn refused(test: &mut Test) {
    test.window.click("session-a");
    test.says([UiUpdate::NoKey {
        session_id: "a".to_owned(),
        provider: "acme".to_owned(),
        message: String::new(),
    }]);
    let mut config = Config::default();
    let address = Some("https://api.acme.example/v1".to_owned());
    config.providers.entry("acme".to_owned()).or_default().base_url = address;
    test.says([UiUpdate::Settings(Box::new(config))]);
    test.window.click("add-key");
    test.frames();
    test.asked();
}

fn said(test: &Test) -> Option<&Said> {
    test.window.state.connect.form.as_ref().map(|form| form.said())
}

#[test]
fn a_key_is_asked_about_before_it_is_saved() -> Fallible {
    let mut test = opened();
    refused(&mut test);
    types_into(&mut test, "provider-key", "sk-test");
    test.window.click("send-form");
    let asked = test.asked();
    let first = number(&asked).ok_or("nobody asked the provider")?;
    assert_eq!(said(&test), Some(&Said::Asked));

    test.says([UiUpdate::KeyChecked(first, KeyCheck::Works)]);
    assert_eq!(said(&test), Some(&Said::Heard(KeyCheck::Works)));
    test.window.click("send-form");
    let save = UiAction::SaveKey {
        provider: "acme".to_owned(),
        key: "sk-test".to_owned(),
    };
    assert_eq!(test.asked(), [save]);

    test.says([UiUpdate::KeySaved {
        provider: "acme".to_owned(),
        failed: None,
    }]);
    assert_eq!(test.window.state.over, None);
    assert!(matches!(
        test.window.state.tale.talk.last(),
        Some(Part::Trouble(what)) if what.again && !what.wants_key
    ));
    Ok(())
}

#[test]
fn an_answer_about_another_key_is_forgotten() -> Fallible {
    let mut test = opened();
    refused(&mut test);
    types_into(&mut test, "provider-key", "sk-old");
    test.window.click("send-form");
    let first = number(&test.asked()).ok_or("nobody asked the provider")?;
    types_into(&mut test, "provider-key", "er");
    test.says([UiUpdate::KeyChecked(first, KeyCheck::Works)]);
    assert_eq!(said(&test), Some(&Said::Nothing));
    Ok(())
}

#[test]
fn a_key_that_was_not_saved_says_why() -> Fallible {
    let mut test = opened();
    refused(&mut test);
    types_into(&mut test, "provider-key", "sk-test");
    test.window.click("send-form");
    let first = number(&test.asked()).ok_or("nobody asked the provider")?;
    test.says([UiUpdate::KeyChecked(
        first,
        KeyCheck::Unknown("no connection".to_owned()),
    )]);
    test.window.click("send-form");
    test.says([UiUpdate::KeySaved {
        provider: "acme".to_owned(),
        failed: Some("the keychain is locked".to_owned()),
    }]);
    assert!(matches!(said(&test), Some(Said::Wrong(words)) if words.contains("locked")));
    assert_eq!(test.window.state.over, Some(Over::Providers));
    Ok(())
}

#[test]
fn another_server_needs_a_name_and_an_address() -> Fallible {
    let mut test = opened();
    test.window.state.connect_to(None);
    test.frames();
    test.asked();
    test.window.click("send-form");
    assert!(matches!(said(&test), Some(Said::Wrong(_))));
    types_into(&mut test, "server-name", "Office");
    types_into(&mut test, "server-address", "http://10.0.0.12:8000/v1");
    test.window.click("send-form");
    let first = number(&test.asked()).ok_or("nobody asked the server")?;
    test.says([UiUpdate::KeyChecked(first, KeyCheck::Open)]);
    test.window.click("send-form");
    let address = Setting::ProviderBaseUrl {
        provider: "Office".to_owned(),
        base_url: "http://10.0.0.12:8000/v1".to_owned(),
    };
    assert_eq!(test.asked(), [UiAction::Save(vec![address])]);
    assert_eq!(test.window.state.over, None);
    Ok(())
}

#[test]
fn a_local_provider_connects_without_a_key() -> Fallible {
    let mut test = opened();
    let mut config = Config::default();
    config.providers.entry("ollama".to_owned()).or_default().base_url = Some("http://localhost:11434/v1".to_owned());
    test.says([
        UiUpdate::Settings(Box::new(config)),
        UiUpdate::Usable(vec!["ollama".to_owned()]),
    ]);
    test.window.state.connect_to(Some("ollama"));
    test.frames();
    test.asked();
    assert!(
        test.window
            .state
            .connect
            .form
            .as_ref()
            .is_some_and(|form| form.is_ready()),
        "a local provider needs no key"
    );
    test.window.click("send-form");
    assert_eq!(test.asked(), [UiAction::RerunDoctor]);
    assert_eq!(test.window.state.over, None);
    Ok(())
}

#[test]
fn enter_in_the_key_field_asks_about_the_key() -> Fallible {
    let mut test = opened();
    refused(&mut test);
    types_into(&mut test, "provider-key", "sk-test");
    test.window.key(rune::KeyEvent::from(rune::Key::Enter));
    test.frames();
    assert!(
        number(&test.asked()).is_some(),
        "enter in the key field asks the provider"
    );
    Ok(())
}

#[test]
fn an_empty_model_menu_says_why() {
    let mut test = opened();
    let why = |test: &Test| test.window.state.connect.none.clone();
    test.says([UiUpdate::NoModelList("no connection".to_owned())]);
    assert_eq!(why(&test), NoModels::NotLoaded("no connection".to_owned()));
    test.says([UiUpdate::Usable(vec!["ollama".to_owned()])]);
    assert_eq!(why(&test), NoModels::NoneHere("ollama".to_owned()));
}

#[test]
fn a_wait_for_the_provider_can_be_ended() {
    let mut test = opened();
    test.window.click("session-a");
    test.asked();
    let waits = Event::SessionRetrying {
        session_id: "a".to_owned(),
        message: "acme could not be reached".to_owned(),
        attempt: 1,
        wait_ms: 60_000,
    };
    test.says([UiUpdate::Event(waits)]);
    test.window.click("try-now");
    assert_eq!(test.asked(), [UiAction::Session("a".to_owned(), SessionAction::TryNow)]);
    assert_eq!(test.window.state.tale.again, None);
}
