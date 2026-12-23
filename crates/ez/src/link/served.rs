//! A window's connection to the background server: made, kept and made again.

use std::io::{BufRead, BufReader};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ez_models::{Catalog, default_catalog_cache_path};
use ez_tui::{UiAction, UiUpdate};

use crate::host::Updates;
use crate::link::{Link, Way, server_dir};
use crate::server::{Hello, News, Place, Program, WIRE, Wants, call, line};

/// How a connection ended.
enum Ending {
    /// With a goodbye, and the program that takes over if a newer one does.
    Planned(Option<PathBuf>),
    /// Without a word.
    Broken,
}

impl Link {
    /// Keeps this window connected to a server for as long as it is open.
    pub(super) fn keep_connected(&self, updates: &Updates) {
        let place = server_dir().and_then(|dir| Place::open(&dir).ok());
        let (Some(place), Ok(me)) = (place, Program::this()) else {
            return self.host_here(updates);
        };
        let mut program = me.path.clone();
        let hello = Hello {
            wire: WIRE,
            program: me.path,
            stamp: me.stamp,
            wants: Wants::Window,
        };
        while !self.lock().closed {
            let Ok((welcome, reader)) = call(&place, &program, &hello) else {
                return self.host_here(updates);
            };
            if welcome.wire > WIRE {
                let next = "quit and reopen ez to use the new version";
                return toast(updates, "ez was updated", next, true);
            }
            if welcome.wire < WIRE {
                toast(
                    updates,
                    "ez was updated",
                    "waiting for the previous version to finish its current turns",
                    false,
                );
                wait_for_end(reader);
                continue;
            }
            let since = Instant::now();
            match self.carry(reader, updates) {
                Ending::Planned(Some(next)) => program = next,
                Ending::Planned(None) => {
                    toast(
                        updates,
                        "the background server was stopped",
                        "it restarts with your next message",
                        false,
                    );
                    self.wait_for_something_to_send();
                }
                Ending::Broken if self.lock().closed => {}
                Ending::Broken => {
                    toast(
                        updates,
                        "the background server stopped unexpectedly",
                        "restarting it",
                        true,
                    );
                    // One that cannot stay up is not started in a tight circle.
                    std::thread::sleep(Duration::from_secs(1).saturating_sub(since.elapsed()));
                }
            }
        }
    }

    /// Sends what the user does and shows what comes back, until the server ends.
    fn carry(&self, mut reader: BufReader<UnixStream>, updates: &Updates) -> Ending {
        let start = line(&self.lock().start);
        let opened = start.and_then(|start| {
            use std::io::Write;
            reader.get_mut().write_all(&start)?;
            reader.get_ref().try_clone()
        });
        let Ok(stream) = opened else {
            return Ending::Broken;
        };
        let _ = updates.send(UiUpdate::Background(true));
        self.connect(Way::Server(stream));
        let mut ending = Ending::Broken;
        let mut late = Vec::new();
        let mut text = String::new();
        while reader.read_line(&mut text).is_ok_and(|read| read > 0) {
            match serde_json::from_str(&text) {
                Ok(News::Update(update)) => drop(updates.send(update)),
                Ok(News::Catalog) => {
                    let catalog = Catalog::load(default_catalog_cache_path().as_deref(), None);
                    let _ = updates.send(UiUpdate::Catalog(catalog));
                }
                Ok(News::Late(action)) => late.push(action),
                Ok(News::Bye { next }) => {
                    ending = Ending::Planned(next);
                    // Nothing more goes this way. The server answers with what came too late.
                    self.lock().way = Way::Down;
                    let _ = reader.get_ref().shutdown(Shutdown::Write);
                }
                // Half a line, from a server that broke off in the middle of it.
                Err(_) => break,
            }
            text.clear();
        }
        self.go_down(late);
        ending
    }

    /// Puts what came too late in front of what the user has done since.
    fn go_down(&self, late: Vec<UiAction>) {
        let mut state = self.lock();
        state.way = Way::Down;
        state.waiting.splice(0..0, late);
    }

    fn wait_for_something_to_send(&self) {
        let idle = |state: &mut super::State| state.waiting.is_empty() && !state.closed;
        drop(self.changed.wait_while(self.lock(), idle));
    }
}

fn wait_for_end(mut reader: BufReader<UnixStream>) {
    while reader.fill_buf().is_ok_and(|bytes| !bytes.is_empty()) {
        let read = reader.buffer().len();
        reader.consume(read);
    }
}

fn toast(updates: &Updates, text: &str, sub: &str, error: bool) {
    let _ = updates.send(UiUpdate::Toast {
        text: text.to_owned(),
        sub: Some(sub.to_owned()),
        error,
    });
}
