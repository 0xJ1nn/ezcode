//! One browser and what a model can do with it. How it reads a page is in `reading.rs`.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::time::Instant;

use crate::chrome::Chrome;
use crate::keys::Key;
use crate::numbers::{Numbers, Thing};
use crate::pipe::{BrowserError, Pipe, lock, text};
use crate::tabs::{Tab, Tabs};

/// How long a page has to begin with what a click or a key started.
const START_WAIT: Duration = Duration::from_millis(150);
/// How long a page that shows already may go on loading before it is read as it is.
const LOAD_WAIT: Duration = Duration::from_secs(10);
/// How often a page is looked at while it loads.
const PACE: Duration = Duration::from_millis(25);

/// A browser that runs.
#[derive(Debug)]
pub(crate) struct Browser {
    chrome: Chrome,
    pub(crate) pipe: Pipe,
    tabs: Arc<Mutex<Tabs>>,
    pub(crate) numbers: Numbers,
}

impl Browser {
    /// Starts `program`. `time` is how long a page may be silent.
    pub(crate) async fn start(program: &std::path::Path, time: Option<Duration>) -> Result<Self, BrowserError> {
        let failed = |error| BrowserError::Refused(format!("{} did not start: {error}", program.display()));
        let (chrome, input, output) = Chrome::start(program).map_err(failed)?;
        let tabs = Arc::new(Mutex::new(Tabs::default()));
        let heard = Arc::clone(&tabs);
        let pipe = Pipe::new(input, output, time, move |happening| lock(&heard).hear(happening));
        let browser = Self {
            chrome,
            pipe,
            tabs,
            numbers: Numbers::default(),
        };
        let why = match browser.prepare().await {
            Ok(()) => return Ok(browser),
            Err(BrowserError::Refused(why)) => why,
            Err(BrowserError::Closed) => "ended as soon as it was started; run it yourself to see why".to_owned(),
            Err(BrowserError::Late(seconds)) => format!("did not answer for {seconds} seconds after its start"),
        };
        browser.end().await;
        Err(BrowserError::Refused(format!("{} {why}", program.display())))
    }

    async fn prepare(&self) -> Result<(), BrowserError> {
        let all = json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true });
        self.pipe.call("", "Target.setAutoAttach", all).await?;
        let no_files = json!({ "behavior": "deny", "eventsEnabled": true });
        self.pipe.call("", "Browser.setDownloadBehavior", no_files).await?;
        Ok(())
    }

    /// Ends the browser, which it does when its pipes close, and deletes its profile.
    pub(crate) async fn end(self) {
        drop(self.pipe);
        self.chrome.end().await;
    }

    pub(crate) fn tabs(&self) -> MutexGuard<'_, Tabs> {
        lock(&self.tabs)
    }

    /// The tab calls are for, in a new one when there is none.
    pub(crate) async fn tab(&self) -> Result<Tab, BrowserError> {
        if self.tabs().now().is_none() {
            let empty = json!({ "url": "about:blank" });
            self.pipe.call("", "Target.createTarget", empty).await?;
        }
        let begin = Instant::now();
        loop {
            // The browser tells of a tab at its own time.
            if let Some(tab) = self.tabs().now() {
                return Ok(tab.clone());
            }
            if begin.elapsed() > LOAD_WAIT {
                return Err(BrowserError::Refused("the browser opened no tab".to_owned()));
            }
            tokio::time::sleep(PACE).await;
        }
    }

    /// Opens an address and waits until the page is there.
    pub(crate) async fn open(&mut self, address: &str) -> Result<(), BrowserError> {
        let tab = self.tab().await?;
        let went = self
            .pipe
            .call(&tab.session, "Page.navigate", json!({ "url": address }))
            .await?;
        // A file that is offered in place of a page is no page, and `news` says so.
        match went["errorText"].as_str() {
            Some(why) if went["isDownload"] != true && !why.is_empty() => {
                Err(BrowserError::Refused(format!("{address} did not open: {why}")))
            }
            _ => self.settle(&tab.session).await,
        }
    }

    /// Waits until the page has loaded what the last step started.
    async fn settle(&self, session: &str) -> Result<(), BrowserError> {
        tokio::time::sleep(START_WAIT).await;
        let begin = Instant::now();
        while begin.elapsed() < LOAD_WAIT {
            // Fails when the page hangs, which is how that is noticed.
            self.pipe
                .call(session, "DOM.getDocument", json!({ "depth": 0 }))
                .await?;
            let is_loading = self
                .tabs()
                .all
                .values()
                .any(|tab| tab.session == session && tab.is_loading);
            if !is_loading {
                return Ok(());
            }
            tokio::time::sleep(PACE).await;
        }
        self.tabs().news.push("The page is still loading.".to_owned());
        Ok(())
    }

    fn thing(&self, number: u64, tab: &Tab) -> Result<Thing, BrowserError> {
        let found = self
            .numbers
            .find(number)
            .filter(|_| self.numbers.is_for(&tab.session, tab.page));
        found.cloned().ok_or_else(|| {
            BrowserError::Refused(format!(
                "there is nothing with the number {number} on this page; read it again"
            ))
        })
    }

    /// Clicks in the middle of a thing with real mouse events, which a page cannot tell from a hand.
    pub(crate) async fn click(&mut self, number: u64, says_yes: bool) -> Result<(), BrowserError> {
        let tab = self.tab().await?;
        let thing = self.thing(number, &tab)?;
        let node = json!({ "backendNodeId": thing.node });
        let session = thing.session.as_str();
        self.pipe
            .call(session, "DOM.scrollIntoViewIfNeeded", node.clone())
            .await?;
        let quads = self.pipe.call(session, "DOM.getContentQuads", node).await?;
        let corners: Vec<f64> = quads["quads"][0]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect();
        let [left, top, _, _, right, bottom, ..] = corners[..] else {
            return Err(BrowserError::Refused(format!(
                "{number} has no place on the page to click on"
            )));
        };
        let (across, down) = self.corner(session).await?;
        let (x, y) = ((left + right) / 2.0 + across, (top + bottom) / 2.0 + down);
        self.tabs().says_yes = says_yes;
        for (kind, button, count) in [
            ("mouseMoved", "none", 0),
            ("mousePressed", "left", 1),
            ("mouseReleased", "left", 1),
        ] {
            let event = json!({ "type": kind, "x": x, "y": y, "button": button, "clickCount": count });
            self.pipe.call(&tab.session, "Input.dispatchMouseEvent", event).await?;
        }
        let settled = self.settle(&tab.session).await;
        self.tabs().says_yes = false;
        settled
    }

    /// Where the frame of a session begins on the page. A frame of another site counts from its own corner.
    async fn corner(&self, session: &str) -> Result<(f64, f64), BrowserError> {
        let (mut across, mut down) = (0.0, 0.0);
        let mut session = session.to_owned();
        loop {
            let frame = self
                .tabs()
                .frames
                .iter()
                .find(|frame| frame.session == session)
                .cloned();
            let Some(frame) = frame else {
                return Ok((across, down));
            };
            let owner = json!({ "frameId": frame.id });
            let owner = self.pipe.call(&frame.around, "DOM.getFrameOwner", owner).await?;
            let place = json!({ "backendNodeId": owner["backendNodeId"] });
            let place = self.pipe.call(&frame.around, "DOM.getBoxModel", place).await?;
            across += place["model"]["content"][0].as_f64().unwrap_or_default();
            down += place["model"]["content"][1].as_f64().unwrap_or_default();
            session = frame.around;
        }
    }

    /// Puts `words` into a field in place of what stands there, or picks that choice of a list.
    pub(crate) async fn write(&mut self, number: u64, words: &str) -> Result<(), BrowserError> {
        let tab = self.tab().await?;
        let thing = self.thing(number, &tab)?;
        let node = json!({ "backendNodeId": thing.node });
        let about = self.pipe.call(&thing.session, "DOM.describeNode", node.clone()).await?;
        self.pipe.call(&thing.session, "DOM.focus", node).await?;
        if about["node"]["nodeName"] == "SELECT" {
            return self.choose(&thing, words, &tab.session).await;
        }
        // The browser's own commands, so that the page hears of it as from a keyboard.
        let all = json!({ "type": "rawKeyDown", "commands": ["selectAll"] });
        self.pipe.call(&thing.session, "Input.dispatchKeyEvent", all).await?;
        if words.is_empty() {
            for event in Key::Backspace.press() {
                self.pipe.call(&thing.session, "Input.dispatchKeyEvent", event).await?;
            }
        } else {
            self.pipe
                .call(&thing.session, "Input.insertText", json!({ "text": words }))
                .await?;
        }
        self.settle(&tab.session).await
    }

    /// Picks a choice of a list the way it is done with a keyboard, by typing its words.
    async fn choose(&self, list: &Thing, words: &str, tab: &str) -> Result<(), BrowserError> {
        for letter in words.chars() {
            // A letter without its key going down is lost after a command such as `selectAll`.
            for event in [
                json!({ "type": "keyDown", "text": letter, "key": letter }),
                json!({ "type": "keyUp", "key": letter }),
            ] {
                self.pipe.call(&list.session, "Input.dispatchKeyEvent", event).await?;
            }
        }
        self.settle(tab).await?;
        let node = json!({ "backendNodeId": list.node, "fetchRelatives": false });
        let now = self
            .pipe
            .call(&list.session, "Accessibility.getPartialAXTree", node)
            .await?;
        let now = text(&now["nodes"][0]["value"]["value"]);
        if now.trim() != words.trim() {
            return Err(BrowserError::Refused(format!(
                "{words:?} is no choice of this list, which is at {now:?}; the page has its choices below it"
            )));
        }
        Ok(())
    }

    /// Presses a key where the page has its focus.
    pub(crate) async fn press(&mut self, key: Key, says_yes: bool) -> Result<(), BrowserError> {
        let tab = self.tab().await?;
        self.tabs().says_yes = says_yes;
        for event in key.press() {
            self.pipe.call(&tab.session, "Input.dispatchKeyEvent", event).await?;
        }
        let settled = self.settle(&tab.session).await;
        self.tabs().says_yes = false;
        settled
    }

    /// Goes to another open tab.
    pub(crate) async fn turn_to(&mut self, number: u64) -> Result<(), BrowserError> {
        let tab = self.tabs().all.get(&number).cloned();
        let Some(tab) = tab else {
            let tabs = self.tabs();
            let open: Vec<String> = tabs.all.keys().map(u64::to_string).collect();
            let open = open.join(", ");
            return Err(BrowserError::Refused(format!(
                "there is no tab {number}; open are {open}"
            )));
        };
        self.tabs().current = Some(number);
        // A page behind another one is neither drawn nor clicked.
        self.pipe.call(&tab.session, "Page.bringToFront", json!({})).await?;
        Ok(())
    }

    /// Closes a tab that no longer answers. The next page gets a new one.
    pub(crate) async fn give_up(&mut self) -> Result<(), BrowserError> {
        let tab = self.tabs().now().cloned();
        if let Some(tab) = tab {
            let about = json!({ "targetId": tab.target });
            self.pipe.call("", "Target.closeTarget", about).await?;
            let mut tabs = self.tabs();
            tabs.all.retain(|_, open| open.session != tab.session);
            tabs.current = tabs.all.keys().next_back().copied();
        }
        Ok(())
    }
}
