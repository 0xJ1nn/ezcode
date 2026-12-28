//! What a browser shows, as text and as a picture, without the passwords in it.

use serde_json::{Value, json};

use crate::browser::Browser;
use crate::numbers::Thing;
use crate::outline;
use crate::pipe::{BrowserError, text};
use crate::tabs::Tab;

/// Covers what stands in a field.
const COVER: &str = "-webkit-text-security: disc !important";

impl Browser {
    /// What is on the page, after what happened since it was read last.
    pub(crate) async fn read(&mut self) -> Result<String, BrowserError> {
        let tab = self.tab().await?;
        self.numbers.turn_to(&tab.session, tab.page);
        let frames = self.sessions(&tab);
        let mut page = String::new();
        for session in &frames {
            match self.read_frames(session, &mut page).await {
                // A frame can go away while the page is read. The page itself has to answer.
                Err(BrowserError::Refused(_)) if *session != tab.session => {}
                read => read?,
            }
        }
        let about = json!({ "targetId": tab.target });
        let about = self.pipe.call("", "Target.getTargetInfo", about).await?;
        let about = &about["targetInfo"];
        let mut all = format!("{}\n{}\n", text(&about["title"]), text(&about["url"]));
        let (news, tabs) = {
            let mut tabs = self.tabs();
            let numbers: Vec<String> = tabs.all.keys().map(u64::to_string).collect();
            let now = tabs.current.unwrap_or_default();
            (std::mem::take(&mut tabs.news), (numbers, now))
        };
        if tabs.0.len() > 1 {
            all.push_str(&format!("Tab {} of the open tabs {}\n", tabs.1, tabs.0.join(", ")));
        }
        all.push('\n');
        for line in news {
            all.push_str(&format!("{line}\n"));
        }
        all.push_str(if page.is_empty() { "The page is empty.\n" } else { &page });
        Ok(self.numbers.without_secrets(all))
    }

    /// The sessions of a tab: its own, and those of its frames from other sites.
    fn sessions(&self, tab: &Tab) -> Vec<String> {
        let tabs = self.tabs();
        let mut sessions = vec![tab.session.clone()];
        let mut at = 0;
        while let Some(around) = sessions.get(at).cloned() {
            let inside = tabs.frames.iter().filter(|frame| frame.around == around);
            sessions.extend(inside.map(|frame| frame.session.clone()));
            at += 1;
        }
        sessions
    }

    async fn learn_secrets(&mut self, session: &str) -> Result<(), BrowserError> {
        let whole = json!({ "depth": -1, "pierce": true });
        let document = self.pipe.call(session, "DOM.getFlattenedDocument", whole).await?;
        if self.numbers.learn_secrets(session, &document) {
            let no_styles = json!({ "computedStyles": [] });
            let snapshot = self
                .pipe
                .call(session, "DOMSnapshot.captureSnapshot", no_styles)
                .await?;
            self.numbers.learn_words(session, &snapshot);
        }
        Ok(())
    }

    async fn read_frames(&mut self, session: &str, page: &mut String) -> Result<(), BrowserError> {
        self.learn_secrets(session).await?;
        let tree = self.pipe.call(session, "Page.getFrameTree", json!({})).await?;
        let mut open = vec![&tree["frameTree"]];
        while let Some(frame) = open.pop() {
            open.extend(frame["childFrames"].as_array().into_iter().flatten());
            let id = json!({ "frameId": frame["frame"]["id"] });
            match self.pipe.call(session, "Accessibility.getFullAXTree", id).await {
                Ok(tree) => outline::add(page, session, &tree, &mut self.numbers),
                // Another process has this frame, which comes with a session of its own.
                Err(BrowserError::Refused(_)) if frame["frame"].get("parentId").is_some() => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// What the page looks like, as PNG in base64. Password fields are covered, also those the page shows in plain.
    pub(crate) async fn picture(&mut self) -> Result<String, BrowserError> {
        let tab = self.tab().await?;
        self.numbers.turn_to(&tab.session, tab.page);
        for session in self.sessions(&tab) {
            match self.learn_secrets(&session).await {
                Err(BrowserError::Refused(_)) if session != tab.session => {}
                learned => learned?,
            }
        }
        let mut before = Vec::new();
        for field in self.numbers.secrets() {
            before.extend(self.cover(field).await?);
        }
        let shot = self
            .pipe
            .call(&tab.session, "Page.captureScreenshot", json!({ "format": "png" }))
            .await;
        for (session, style) in before {
            self.pipe.call(&session, "DOM.setAttributeValue", style).await?;
        }
        Ok(text(&shot?["data"]))
    }

    /// Covers a field, and gives what makes it as it was. `None` when the field has gone.
    async fn cover(&self, field: &Thing) -> Result<Option<(String, Value)>, BrowserError> {
        let node = json!({ "backendNodeIds": [field.node] });
        let found = match self
            .pipe
            .call(&field.session, "DOM.pushNodesByBackendIdsToFrontend", node)
            .await
        {
            Err(BrowserError::Refused(_)) => return Ok(None),
            found => found?,
        };
        let id = found["nodeIds"][0].as_u64().filter(|id| *id != 0);
        let Some(id) = id else {
            return Ok(None);
        };
        let all = self
            .pipe
            .call(&field.session, "DOM.getAttributes", json!({ "nodeId": id }))
            .await?;
        let all: Vec<&str> = all["attributes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let style = all
            .as_chunks::<2>()
            .0
            .iter()
            .find(|pair| pair[0] == "style")
            .map_or("", |pair| pair[1]);
        let to = |style: &str| json!({ "nodeId": id, "name": "style", "value": style });
        let covered = to(&format!("{style};{COVER}"));
        self.pipe.call(&field.session, "DOM.setAttributeValue", covered).await?;
        Ok(Some((field.session.clone(), to(style))))
    }
}
