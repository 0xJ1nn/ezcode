//! The numbers a model uses for the things on a page, and which of them hold passwords.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::outline::quoted;

/// Passwords shorter than this are not looked for in the text around them, where they would match anything.
const SHORTEST: usize = 4;

/// One thing on a page: where it is, and the browser's own number for it, which counts only there.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Thing {
    pub(crate) session: String,
    pub(crate) node: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Numbers {
    /// The tab and the page of it these numbers are for.
    page: Option<(String, u64)>,
    all: HashMap<u64, Thing>,
    known: HashMap<Thing, u64>,
    /// Fields that hold a password, or once did: a page can turn one into a plain field to show it.
    secrets: HashSet<Thing>,
    /// What stands in those fields.
    words: HashSet<String>,
    last: u64,
}

impl Numbers {
    /// Begins anew when the tab shows another page. Numbers are never used again, so an old one is known as old.
    pub(crate) fn turn_to(&mut self, session: &str, page: u64) {
        let now = Some((session.to_owned(), page));
        if self.page != now {
            self.page = now;
            self.all.clear();
            self.known.clear();
            self.secrets.clear();
            self.words.clear();
        }
    }

    /// Whether these numbers are for that page.
    pub(crate) fn is_for(&self, session: &str, page: u64) -> bool {
        self.page
            .as_ref()
            .is_some_and(|(tab, shown)| tab == session && *shown == page)
    }

    pub(crate) fn of(&mut self, thing: &Thing) -> u64 {
        if let Some(number) = self.known.get(thing) {
            return *number;
        }
        self.last += 1;
        self.all.insert(self.last, thing.clone());
        self.known.insert(thing.clone(), self.last);
        self.last
    }

    pub(crate) fn find(&self, number: u64) -> Option<&Thing> {
        self.all.get(&number)
    }

    pub(crate) fn is_secret(&self, thing: &Thing) -> bool {
        self.secrets.contains(thing)
    }

    /// The password fields found so far.
    pub(crate) fn secrets(&self) -> impl Iterator<Item = &Thing> {
        self.secrets.iter()
    }

    /// Takes passwords out of a text, also where the page repeats one in plain sight.
    pub(crate) fn without_secrets(&self, mut text: String) -> String {
        for word in &self.words {
            let written = quoted(word);
            text = text.replace(written.trim_matches('"'), "(password, not shown)");
        }
        text
    }

    /// Finds the password fields in what `DOM.getFlattenedDocument` gives. True when there are any.
    pub(crate) fn learn_secrets(&mut self, session: &str, document: &Value) -> bool {
        for node in document["nodes"].as_array().into_iter().flatten() {
            if is_password(node) {
                self.secrets.insert(Thing {
                    session: session.to_owned(),
                    node: node["backendNodeId"].as_u64().unwrap_or_default(),
                });
            }
        }
        self.secrets.iter().any(|field| field.session == session)
    }

    /// Finds what stands in the password fields, in what `DOMSnapshot.captureSnapshot` gives.
    pub(crate) fn learn_words(&mut self, session: &str, snapshot: &Value) {
        for document in snapshot["documents"].as_array().into_iter().flatten() {
            let (nodes, values) = (&document["nodes"], &document["nodes"]["inputValue"]);
            let places = values["index"].as_array().into_iter().flatten().filter_map(index);
            let words = values["value"].as_array().into_iter().flatten().filter_map(index);
            for (place, word) in places.zip(words) {
                let field = Thing {
                    session: session.to_owned(),
                    node: nodes["backendNodeId"][place].as_u64().unwrap_or_default(),
                };
                let word = snapshot["strings"][word].as_str().unwrap_or_default();
                if self.secrets.contains(&field) && word.chars().count() >= SHORTEST {
                    self.words.insert(word.to_owned());
                }
            }
        }
    }
}

fn index(value: &Value) -> Option<usize> {
    value.as_u64()?.try_into().ok()
}

fn is_password(node: &Value) -> bool {
    let attributes = node["attributes"].as_array().map(Vec::as_slice).unwrap_or_default();
    node["nodeName"] == "INPUT"
        && attributes.as_chunks::<2>().0.iter().any(|pair| {
            let value = pair[1].as_str().unwrap_or_default().to_ascii_lowercase();
            match pair[0].as_str() {
                Some("type") => value == "password",
                Some("autocomplete") => value.contains("password") || value.contains("one-time-code"),
                _ => false,
            }
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Numbers, Thing};

    fn thing(node: u64) -> Thing {
        Thing {
            session: "s".to_owned(),
            node,
        }
    }

    #[test]
    fn a_field_that_held_a_password_stays_secret() {
        let page = |kind: &str| {
            json!({ "nodes": [
                { "backendNodeId": 11, "nodeName": "INPUT", "attributes": ["TYPE", "x", "type", kind] },
                { "backendNodeId": 14, "nodeName": "INPUT", "attributes": ["type", "text"] },
            ] })
        };
        let mut numbers = Numbers::default();
        numbers.turn_to("s", 1);
        assert!(!numbers.learn_secrets("s", &page("text")));
        assert!(numbers.learn_secrets("s", &page("Password")));
        assert!(numbers.learn_secrets("s", &page("text")));
        assert_eq!(
            (numbers.is_secret(&thing(11)), numbers.is_secret(&thing(14))),
            (true, false)
        );

        let values = json!({ "index": [1, 2], "value": [0, 1] });
        let nodes = json!({ "backendNodeId": [1, 11, 14], "inputValue": values });
        numbers.learn_words(
            "s",
            &json!({ "documents": [{ "nodes": nodes }], "strings": ["pass \"word", "plain"] }),
        );
        let page = format!("link {:?} {:?}", "see pass \"word here", "plain");
        assert_eq!(
            numbers.without_secrets(page),
            "link \"see (password, not shown) here\" \"plain\""
        );
        numbers.turn_to("s", 2);
        assert!(!numbers.is_secret(&thing(11)));
    }

    #[test]
    fn a_number_of_an_earlier_page_is_not_used_again() {
        let mut numbers = Numbers::default();
        numbers.turn_to("s", 1);
        assert_eq!(
            (numbers.of(&thing(5)), numbers.of(&thing(6)), numbers.of(&thing(5))),
            (1, 2, 1)
        );
        numbers.turn_to("s", 2);
        assert_eq!(numbers.find(1), None);
        assert_eq!(numbers.of(&thing(5)), 3);
    }
}
