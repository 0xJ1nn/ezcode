//! What is open in the browser, kept up to date by what the browser tells.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::outline::quoted;
use crate::pipe::{Command, Happening, text};

/// One tab.
#[derive(Debug, Default, Clone)]
pub(crate) struct Tab {
    /// The name commands to it carry.
    pub(crate) session: String,
    /// The name the browser itself has for it.
    pub(crate) target: String,
    /// It began to load a page and has not ended.
    pub(crate) is_loading: bool,
    /// How many pages it has shown. Numbers of an earlier one no longer count.
    pub(crate) page: u64,
}

/// A frame that runs in a process of its own, because it is from another site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) session: String,
    /// The session of the page or frame around it.
    pub(crate) around: String,
    /// The frame's own name, which is also its target.
    pub(crate) id: String,
}

/// Every tab, by the number the model knows it by.
#[derive(Debug, Default)]
pub(crate) struct Tabs {
    pub(crate) all: BTreeMap<u64, Tab>,
    /// The one that calls are for.
    pub(crate) current: Option<u64>,
    pub(crate) frames: Vec<Frame>,
    /// What the model should read with its next answer.
    pub(crate) news: Vec<String>,
    /// Whether the next question of a page is answered with yes.
    pub(crate) says_yes: bool,
    last: u64,
}

impl Tabs {
    /// The tab that calls are for.
    pub(crate) fn now(&self) -> Option<&Tab> {
        self.all.get(&self.current?)
    }

    /// Takes in what happened, and says what to answer.
    pub(crate) fn hear(&mut self, happening: Happening) -> Vec<Command> {
        let Happening { session, name, about } = happening;
        match name.as_str() {
            "Target.attachedToTarget" => self.attached(session, &about),
            "Target.detachedFromTarget" => {
                self.gone(&text(&about["sessionId"]));
                Vec::new()
            }
            "Page.frameStartedLoading" => self.is_loading(&session, &about["frameId"], true),
            "Page.frameStoppedLoading" => self.is_loading(&session, &about["frameId"], false),
            "Page.frameNavigated" if about["frame"].get("parentId").is_none() => {
                if let Some(tab) = self.all.values_mut().find(|tab| tab.session == session) {
                    tab.page += 1;
                }
                Vec::new()
            }
            "Page.javascriptDialogOpening" => vec![self.answer(session, &about)],
            "Page.downloadWillBegin" | "Browser.downloadWillBegin" => {
                let file = quoted(&text(&about["suggestedFilename"]));
                self.news
                    .push(format!("The page offered the file {file}. It was not saved."));
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn attached(&mut self, around: String, about: &Value) -> Vec<Command> {
        let info = &about["targetInfo"];
        let (session, target) = (text(&about["sessionId"]), text(&info["targetId"]));
        // Whatever it is waits until it is told to go on, so nothing is missed.
        let go_on = (session.clone(), "Runtime.runIfWaitingForDebugger", json!({}));
        match info["type"].as_str() {
            Some("page") => {
                self.last += 1;
                let tab = Tab {
                    session: session.clone(),
                    target,
                    ..Tab::default()
                };
                self.all.insert(self.last, tab);
                if self.current.is_none() {
                    self.current = Some(self.last);
                } else {
                    self.news
                        .push(format!("The page opened tab {}. Use tab to go there.", self.last));
                }
            }
            Some("iframe") => self.frames.push(Frame {
                session: session.clone(),
                around,
                id: target,
            }),
            _ => return vec![go_on],
        }
        let also_frames = json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true });
        vec![
            (session.clone(), "Page.enable", json!({})),
            (session.clone(), "DOM.enable", json!({})),
            (session, "Target.setAutoAttach", also_frames),
            go_on,
        ]
    }

    fn gone(&mut self, session: &str) {
        self.frames
            .retain(|frame| frame.session != session && frame.around != session);
        self.all.retain(|_, tab| tab.session != session);
        if self.now().is_none() {
            self.current = self.all.keys().next_back().copied();
        }
    }

    /// Only the page itself counts. Its frames, such as advertisements, may load for ever.
    fn is_loading(&mut self, session: &str, frame: &Value, is_loading: bool) -> Vec<Command> {
        let mut tabs = self.all.values_mut();
        // The frame of a page has the name of its tab.
        if let Some(tab) = tabs.find(|tab| tab.session == session && frame.as_str() == Some(&tab.target)) {
            tab.is_loading = is_loading;
        }
        Vec::new()
    }

    /// A page stands still until its question is answered, so it is answered at once.
    fn answer(&mut self, session: String, about: &Value) -> Command {
        let (kind, words) = (text(&about["type"]), quoted(&text(&about["message"])));
        // A message has only one answer, and to stay on a page would keep the model from leaving it.
        let yes = match kind.as_str() {
            "alert" | "beforeunload" => true,
            _ => std::mem::take(&mut self.says_yes),
        };
        self.news.push(match kind.as_str() {
            "alert" => format!("The page said {words}."),
            "beforeunload" => "The page asked whether to leave it. The answer was yes.".to_owned(),
            _ if yes => format!("The page asked {words}. The answer was yes."),
            _ => format!("The page asked {words}. The answer was no. Click again with yes to agree."),
        });
        (session, "Page.handleJavaScriptDialog", json!({ "accept": yes }))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::Tabs;
    use crate::pipe::Happening;

    fn hear(tabs: &mut Tabs, session: &str, name: &str, about: Value) -> Vec<&'static str> {
        let commands = tabs.hear(Happening {
            session: session.to_owned(),
            name: name.to_owned(),
            about,
        });
        commands.into_iter().map(|(_, method, _)| method).collect()
    }

    fn attach(tabs: &mut Tabs, around: &str, session: &str, kind: &str) {
        let info = json!({ "targetId": format!("t-{session}"), "type": kind });
        let about = json!({ "sessionId": session, "targetInfo": info });
        let commands = hear(tabs, around, "Target.attachedToTarget", about);
        assert_eq!(commands.last(), Some(&"Runtime.runIfWaitingForDebugger"));
    }

    #[test]
    fn a_new_tab_is_told_and_not_taken() {
        let mut tabs = Tabs::default();
        attach(&mut tabs, "", "a", "page");
        attach(&mut tabs, "", "b", "page");
        attach(&mut tabs, "a", "f", "iframe");
        attach(&mut tabs, "", "w", "service_worker");
        assert_eq!((tabs.current, tabs.all.len(), tabs.frames.len()), (Some(1), 2, 1));
        assert_eq!(tabs.news, ["The page opened tab 2. Use tab to go there."]);
        hear(&mut tabs, "", "Target.detachedFromTarget", json!({ "sessionId": "a" }));
        assert_eq!((tabs.current, tabs.all.len(), tabs.frames.len()), (Some(2), 1, 0));
    }

    #[test]
    fn a_question_is_answered_with_no_unless_the_model_said_yes() {
        let mut tabs = Tabs::default();
        let question = || json!({ "type": "confirm", "message": "Delete all?" });
        for (says_yes, expected) in [(false, false), (true, true), (false, false)] {
            tabs.says_yes |= says_yes;
            let commands = tabs.hear(Happening {
                session: "a".to_owned(),
                name: "Page.javascriptDialogOpening".to_owned(),
                about: question(),
            });
            assert_eq!(commands[0].2, json!({ "accept": expected }));
        }
        assert!(tabs.news[0].contains("The answer was no."), "{:?}", tabs.news);
    }

    #[test]
    fn only_the_page_itself_counts_as_loading() {
        let mut tabs = Tabs::default();
        attach(&mut tabs, "", "a", "page");
        hear(
            &mut tabs,
            "a",
            "Page.frameStartedLoading",
            json!({ "frameId": "advert" }),
        );
        assert!(!tabs.all[&1].is_loading);
        hear(&mut tabs, "a", "Page.frameStartedLoading", json!({ "frameId": "t-a" }));
        assert!(tabs.all[&1].is_loading);
        hear(
            &mut tabs,
            "a",
            "Page.frameNavigated",
            json!({ "frame": { "id": "t-a" } }),
        );
        hear(
            &mut tabs,
            "a",
            "Page.frameNavigated",
            json!({ "frame": { "id": "x", "parentId": "t-a" } }),
        );
        hear(&mut tabs, "a", "Page.frameStoppedLoading", json!({ "frameId": "t-a" }));
        assert_eq!((tabs.all[&1].is_loading, tabs.all[&1].page), (false, 1));
    }
}
