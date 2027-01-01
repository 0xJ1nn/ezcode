//! The terminal's window: its connection to the sessions, and what this process does for it by itself.

use std::path::Path;
use std::sync::Arc;
use std::thread::JoinHandle;

use ez_client::{Heard, Link};
use ez_core::secrets::{KeychainStore, SecretError, SecretStore};
use ez_protocol::{Start, UiAction, UiUpdate};
use ez_server::{Configured, remember_key};
use ez_tui::{TuiBridge, WindowUpdate};
use tokio::sync::mpsc;

use crate::clipboard::{copy, save_image};
use crate::commands::collect_doctor_rows;
use crate::errands::{ask_about, open_page};

/// Where the news for the screen goes.
pub(crate) type Screen = mpsc::UnboundedSender<WindowUpdate>;

/// Opens a window on the sessions. The thread ends, with everything handed over, once the bridge is dropped.
pub(crate) fn open(start: Start) -> (TuiBridge, JoinHandle<()>) {
    let (actions, mut taken) = mpsc::unbounded_channel();
    let (updates, news) = mpsc::unbounded_channel();
    let thread = std::thread::spawn(move || {
        let screen = updates.clone();
        let tell = move |heard| {
            let _ = screen.send(match heard {
                Heard::Update(update) => WindowUpdate::Server(*update),
                Heard::Background(on) => WindowUpdate::Background(on),
            });
        };
        let link = Link::open(start, tell, ez_server::host_here);
        let mut errands = Vec::new();
        while let Some(action) = taken.blocking_recv() {
            let (cwd, updates) = (link.start().cwd, updates.clone());
            errands.push(match action {
                UiAction::Copy(text) => std::thread::spawn(move || copy(&text)),
                UiAction::PasteImage => std::thread::spawn(move || paste_image(&updates)),
                UiAction::RerunDoctor => {
                    let link = Arc::clone(&link);
                    std::thread::spawn(move || check_up(&cwd, &updates));
                    link.pass(UiAction::RerunDoctor);
                    continue;
                }
                // Neither is waited for at the end: nobody is there to read the answer.
                UiAction::CheckKey {
                    number,
                    provider,
                    address,
                    key,
                } => {
                    let mut configured = Configured::new(&link.start().cfg);
                    if let Some(address) = address {
                        configured.set_address(&provider, &address);
                    }
                    std::thread::spawn(move || {
                        let said = ask_about(&provider, &key, &configured);
                        let _ = updates.send(WindowUpdate::KeyChecked(number, said));
                    });
                    continue;
                }
                UiAction::OpenPage(page) => {
                    std::thread::spawn(move || open_page(&page, &updates));
                    continue;
                }
                UiAction::SaveKey { provider, key } => {
                    let link = Arc::clone(&link);
                    std::thread::spawn(move || {
                        if save_key(&provider, &key, &updates) {
                            check_up(&cwd, &updates);
                            link.pass(UiAction::RerunDoctor);
                        }
                    })
                }
                UiAction::OAuthLogin { provider } => {
                    let link = Arc::clone(&link);
                    std::thread::spawn(move || {
                        if oauth_login(&provider, &updates) {
                            check_up(&cwd, &updates);
                            link.pass(UiAction::RerunDoctor);
                        }
                    });
                    continue;
                }
                action => {
                    link.pass(action);
                    continue;
                }
            });
        }
        link.close();
        for errand in errands {
            let _ = errand.join();
        }
    });
    let bridge = TuiBridge { actions, updates: news };
    (bridge, thread)
}

fn paste_image(updates: &Screen) {
    let _ = updates.send(match save_image() {
        Some(path) => WindowUpdate::PastedImage(path.display().to_string()),
        None => WindowUpdate::Server(UiUpdate::Toast {
            text: "no image on the clipboard".to_owned(),
            sub: None,
            error: true,
        }),
    });
}

fn check_up(cwd: &Path, updates: &Screen) {
    let _ = updates.send(WindowUpdate::DoctorRows(collect_doctor_rows(cwd)));
}

/// Puts a key into the keychain, which asks the user in front of this window.
fn save_key(provider: &str, key: &str, updates: &Screen) -> bool {
    let (text, sub, error) = match KeychainStore.set(provider, key) {
        Ok(()) => {
            // Without the note the key still works. Only the list of providers may not show it.
            let _ = remember_key(provider);
            let sub = "stored in OS keychain".to_owned();
            (format!("saved {provider} key"), sub, false)
        }
        Err(SecretError::Backend { message, .. }) => (format!("{provider} key not saved"), message, true),
    };
    let sub = Some(sub);
    let _ = updates.send(UiUpdate::Toast { text, sub, error }.into());
    !error
}

/// Runs browser OAuth sign-in in the background for a provider triggered from the TUI.
fn oauth_login(provider: &str, updates: &Screen) -> bool {
    if provider != "openai" {
        let _ = updates.send(
            UiUpdate::Toast {
                text: format!("browser sign-in is available for openai, not {provider}"),
                sub: Some("paste an API key or run `ez login`".to_owned()),
                error: true,
            }
            .into(),
        );
        return false;
    }
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return false;
    };
    let result = runtime.block_on(crate::login::sign_in_openai_browser(
        crate::mcp_sign_in::Browser::Open,
        false,
        |url, opened| {
            let sub = if opened {
                Some("finish sign-in in your browser".to_owned())
            } else {
                Some(url.to_owned())
            };
            let _ = updates.send(
                UiUpdate::Toast {
                    text: "waiting for ChatGPT sign-in…".to_owned(),
                    sub,
                    error: false,
                }
                .into(),
            );
        },
    ));
    match result {
        Ok(()) => {
            let _ = updates.send(
                UiUpdate::Toast {
                    text: "signed in to OpenAI".to_owned(),
                    sub: Some("ChatGPT plan (OAuth)".to_owned()),
                    error: false,
                }
                .into(),
            );
            true
        }
        Err(error) => {
            let _ = updates.send(
                UiUpdate::Toast {
                    text: "OpenAI sign-in failed".to_owned(),
                    sub: Some(error.to_string()),
                    error: true,
                }
                .into(),
            );
            false
        }
    }
}
