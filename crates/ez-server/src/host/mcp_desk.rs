//! The MCP servers of a folder for one window: it lists them while the window shows them, and does what the user wants
//! with one.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ez_core::visible_text;
use ez_ext::{ConnectError, Ended, Found, SignInError};
use ez_protocol::{McpAsk, McpNews, McpServer, McpToolRow, UiUpdate};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::{AbortHandle, JoinSet};

use crate::host::settings::config_for;
use crate::host::{Host, Updates, WindowId};
use crate::mcp::{McpServers, OneServer};

/// What a desk is told.
pub(super) enum DeskNote {
    /// The window asks something.
    Ask(McpAsk),
    /// The user's own servers are these now.
    Own(BTreeMap<String, McpServer>),
}

/// Work on one server that has ended.
enum Done {
    Looked(String, Box<OneServer>, Result<Found, ConnectError>),
    SignedIn(String, Result<(), SignInError>),
    SignedOut(String, Result<Ended, SignInError>),
}

/// A sign-in the user has not finished yet.
struct Waiting {
    landed: Option<oneshot::Sender<String>>,
    job: AbortHandle,
}

struct Desk {
    folder: PathBuf,
    servers: McpServers,
    updates: Updates,
    /// What the user was last shown of each server they looked at.
    looks: BTreeMap<String, (OneServer, Found)>,
    signing_in: Option<Waiting>,
    jobs: JoinSet<Done>,
    /// Hears of each change, once the servers were listed.
    changes: Option<watch::Receiver<u64>>,
    /// The list the window has.
    listed: Option<McpNews>,
}

impl Host {
    /// Does what a window wants with the servers of a folder.
    pub(super) fn mcp(&mut self, window: WindowId, folder: PathBuf, ask: McpAsk) {
        let Some(open) = self.windows.get_mut(&window) else {
            return;
        };
        if ask == McpAsk::Leave {
            open.desks.remove(&folder);
            return;
        }
        let desk = open.desks.entry(folder.clone()).or_insert_with(|| {
            let cfg = config_for(&open.start, &folder);
            let desk = Desk {
                servers: McpServers::new(&cfg, &folder, open.start.env.clone()),
                folder,
                updates: open.updates.clone(),
                looks: BTreeMap::new(),
                signing_in: None,
                jobs: JoinSet::new(),
                changes: None,
                listed: None,
            };
            let (tell, notes) = mpsc::unbounded_channel();
            self.tasks.spawn(desk.run(notes));
            tell
        });
        let _ = desk.send(DeskNote::Ask(ask));
    }
}

impl Desk {
    /// Works until the window does not show the servers any more.
    async fn run(mut self, mut notes: mpsc::UnboundedReceiver<DeskNote>) {
        loop {
            tokio::select! {
                note = notes.recv() => match note {
                    Some(DeskNote::Ask(ask)) => self.take(ask).await,
                    Some(DeskNote::Own(own)) => {
                        self.servers.change(own);
                        self.list().await;
                    }
                    None => return,
                },
                Some(Ok(done)) = self.jobs.join_next() => self.end(done).await,
                () = change(&mut self.changes) => self.list().await,
            }
        }
    }

    async fn take(&mut self, ask: McpAsk) {
        match ask {
            McpAsk::List => {
                self.listed = None;
                self.list().await;
            }
            McpAsk::Leave => {}
            McpAsk::Look(name) => {
                self.looks.remove(&name);
                if let Some(server) = self.named(&name).await {
                    self.jobs.spawn(async move {
                        let found = server.look().await;
                        Done::Looked(name, Box::new(server), found)
                    });
                }
            }
            McpAsk::Allow(name) => {
                let agreed = match self.looks.remove(&name) {
                    Some((server, found)) => server.agree(found),
                    None => Err("look at its tools first".to_owned()),
                };
                self.settle(name, agreed).await;
            }
            McpAsk::Forget(name) => {
                if let Some(server) = self.named(&name).await {
                    self.settle(name, server.forget()).await;
                }
            }
            McpAsk::SignIn(name) => self.sign_in(name).await,
            McpAsk::Landed(address) => {
                if let Some(landed) = self.signing_in.as_mut().and_then(|waiting| waiting.landed.take()) {
                    let _ = landed.send(address);
                }
            }
            McpAsk::StopSignIn => self.stop_sign_in(),
            McpAsk::SignOut(name) => {
                if let Some(server) = self.named(&name).await {
                    self.jobs
                        .spawn(async move { Done::SignedOut(name, server.sign_out().await) });
                }
            }
        }
    }

    /// Gets the page ready, tells the window where it is, and waits for the user to finish there.
    async fn sign_in(&mut self, name: String) {
        self.stop_sign_in();
        let Some(server) = self.named(&name).await else {
            return;
        };
        let (landed, address) = oneshot::channel();
        let (folder, updates) = (self.folder.clone(), self.updates.clone());
        let job = self.jobs.spawn(async move {
            let ready = match server.sign_in().await {
                Ok(ready) => ready,
                Err(error) => return Done::SignedIn(name, Err(error)),
            };
            let page = McpNews::SignInPage {
                name: name.clone(),
                page: ready.page().to_owned(),
            };
            let _ = updates.send(UiUpdate::Mcp(folder, page));
            Done::SignedIn(name, ready.finish(async { address.await.ok() }).await)
        });
        self.signing_in = Some(Waiting {
            landed: Some(landed),
            job,
        });
    }

    fn stop_sign_in(&mut self) {
        if let Some(waiting) = self.signing_in.take() {
            waiting.job.abort();
        }
    }

    async fn end(&mut self, done: Done) {
        match done {
            Done::Looked(name, server, Ok(found)) => {
                let tool = |(name, mark): (&String, &ez_ext::ToolMark)| McpToolRow {
                    name: name.clone(),
                    description: visible_text(&mark.description).trim().to_owned(),
                };
                self.send(McpNews::Found {
                    name: name.clone(),
                    tools: found.tools.iter().map(tool).collect(),
                    changed: found.changed.clone(),
                });
                self.looks.insert(name, (*server, found));
            }
            Done::Looked(name, _, Err(why)) => self.fail(name, why.to_string()),
            Done::SignedIn(name, result) => {
                self.signing_in = None;
                match result {
                    Ok(()) => self.send(McpNews::SignedIn(name)),
                    Err(why) => self.fail(name, why.to_string()),
                }
                self.list().await;
            }
            Done::SignedOut(name, Ok(ended)) => {
                let note = match ended {
                    Ended::Told => None,
                    Ended::NoWay => Some("the server cannot be told, so the key it gave out ends by itself".to_owned()),
                    Ended::Failed(why) => Some(format!("the server could not be told: {why}")),
                };
                self.send(McpNews::SignedOut { name, note });
                self.list().await;
            }
            Done::SignedOut(name, Err(why)) => self.fail(name, why.to_string()),
        }
    }

    async fn named(&self, name: &str) -> Option<OneServer> {
        match self.servers.named(name).await {
            Ok(server) => Some(server),
            Err(why) => {
                self.fail(name.to_owned(), why);
                None
            }
        }
    }

    async fn settle(&mut self, name: String, result: Result<(), String>) {
        match result {
            Ok(()) => self.list().await,
            Err(why) => self.fail(name, why),
        }
    }

    /// Lists the servers, unless the window has just that list.
    async fn list(&mut self) {
        // Before they are read, so no change in between is missed.
        self.changes = self.servers.watch().await;
        let (servers, problems) = self.servers.rows_now().await;
        let list = McpNews::List { servers, problems };
        if self.listed.as_ref() != Some(&list) {
            self.send(list.clone());
            self.listed = Some(list);
        }
    }

    fn fail(&self, name: String, why: String) {
        self.send(McpNews::Failed { name, why });
    }

    fn send(&self, news: McpNews) {
        let _ = self.updates.send(UiUpdate::Mcp(self.folder.clone(), news));
    }
}

/// Waits for the next change; for ever when there is nothing that could change.
async fn change(changes: &mut Option<watch::Receiver<u64>>) {
    if let Some(changes) = changes
        && changes.changed().await.is_ok()
    {
        return;
    }
    std::future::pending().await
}
