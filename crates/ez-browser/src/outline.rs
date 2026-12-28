//! A page the way a screen reader has it: a number, a role, a name and a value for each thing on it.

use std::collections::HashMap;

use serde_json::Value;

use crate::numbers::{Numbers, Thing};

/// Things a person can use. They are shown even when the page gave them no name.
const USABLE: [&str; 12] = [
    "button",
    "checkbox",
    "combobox",
    "link",
    "listbox",
    "menuitem",
    "radio",
    "searchbox",
    "slider",
    "switch",
    "tab",
    "textbox",
];
/// Things a person writes in.
const FIELDS: [&str; 2] = ["searchbox", "textbox"];
/// States that are worth a word, when they are on.
const STATES: [&str; 6] = ["checked", "disabled", "expanded", "invalid", "pressed", "selected"];

/// Adds the lines of one frame, from what `Accessibility.getFullAXTree` gives.
pub(crate) fn add(page: &mut String, session: &str, tree: &Value, numbers: &mut Numbers) {
    let nodes = || tree["nodes"].as_array().into_iter().flatten();
    let all: HashMap<&str, &Value> = nodes()
        .filter_map(|node| Some((node["nodeId"].as_str()?, node)))
        .collect();
    let around = |node: &Value| node["parentId"].as_str().and_then(|parent| all.get(parent).copied());
    // The text of a field is its value already, and must not show when it is a password.
    let is_in_field = |node: &Value| {
        std::iter::successors(around(node), |node| around(node)).any(|node| FIELDS.contains(&word(node, "role")))
    };
    for node in nodes() {
        let (role, name) = (word(node, "role"), word(node, "name"));
        // Parts of a text that is there as a whole already.
        let is_repeated = || around(node).is_some_and(|parent| word(parent, "name") == name) || is_in_field(node);
        let is_part = role == "InlineTextBox" || role == "StaticText" && is_repeated();
        if node["ignored"] == true || is_part {
            continue;
        }
        let thing = Thing {
            session: session.to_owned(),
            node: node["backendDOMNodeId"].as_u64().unwrap_or_default(),
        };
        let is_secret = numbers.is_secret(&thing);
        let value = if is_secret { "" } else { word(node, "value") };
        if name.trim().is_empty() && value.is_empty() && !USABLE.contains(&role) {
            continue;
        }
        page.push_str(&format!("[{}] {role} {}", numbers.of(&thing), quoted(name)));
        if is_secret {
            page.push_str(" (password, not shown)");
        } else if !value.is_empty() {
            page.push_str(&format!(" = {}", quoted(value)));
        }
        for state in states(node) {
            page.push_str(&format!(" ({state})"));
        }
        page.push('\n');
    }
}

/// Text on one line in quotation marks. Letters of every language stay as they are.
pub(crate) fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

fn word<'a>(node: &'a Value, field: &str) -> &'a str {
    node[field]["value"].as_str().unwrap_or_default()
}

fn states(node: &Value) -> impl Iterator<Item = &str> {
    let all = node["properties"].as_array().into_iter().flatten();
    all.filter_map(|property| {
        let name = property["name"].as_str().filter(|name| STATES.contains(name))?;
        let value = &property["value"]["value"];
        (*value == true || *value == "true").then_some(name)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::add;
    use crate::numbers::Numbers;

    fn node(id: u64, parent: u64, role: &str, name: &str) -> Value {
        json!({ "nodeId": id.to_string(), "parentId": parent.to_string(), "backendDOMNodeId": id,
            "role": { "value": role }, "name": { "value": name } })
    }

    #[test]
    fn a_page_reads_like_a_screen_reader_reads_it() {
        let mut field = node(4, 1, "textbox", "Player");
        field["value"] = json!({ "value": "A \"b\"\nc" });
        let mut choice = node(5, 1, "checkbox", "");
        choice["properties"] = json!([
            { "name": "checked", "value": { "value": "true" } },
            { "name": "disabled", "value": { "value": false } },
        ]);
        let mut hidden = node(6, 1, "button", "Hidden");
        hidden["ignored"] = json!(true);
        let tree = json!({ "nodes": [
            node(1, 0, "RootWebArea", "Test"), node(2, 1, "link", "Next"), node(3, 2, "StaticText", "Next"),
            field, choice, hidden, node(7, 4, "generic", ""), node(9, 7, "StaticText", "A"), node(8, 1, "StaticText", "\u{64a}\u{64f}"), node(10, 1, "LineBreak", "\n"),
        ] });
        let mut page = String::new();
        add(&mut page, "s", &tree, &mut Numbers::default());
        let expected = "[1] RootWebArea \"Test\"\n[2] link \"Next\"\n[3] textbox \"Player\" = \"A \\\"b\\\"\\nc\"\n\
                        [4] checkbox \"\" (checked)\n[5] StaticText \"\u{64a}\u{64f}\"\n";
        assert_eq!(page, expected);
    }
}
