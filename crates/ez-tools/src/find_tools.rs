//! Outside tools whose definitions stay out of a request: their names, and the definition of one when asked for.

use std::collections::BTreeMap;

use ez_protocol::ToolResult;
use serde_json::{Value, json};

use crate::outside::{OutsideTool, OutsideTools};

/// What the model calls to read definitions.
pub const FIND_TOOLS: &str = "find_tools";

/// What the model calls a tool with that is not in its list.
pub const USE_TOOL: &str = "use_tool";

/// How many definitions a search answers with. The others are a narrower search or a name away.
const MAX_DEFINITIONS: usize = 5;

/// How much more a word says in the name of a tool than in its description.
const NAME_WEIGHT: f64 = 4.0;

/// What the model is told about [`FIND_TOOLS`], with the name of every tool it can look up.
pub fn find_description(tools: &OutsideTools) -> String {
    let mut servers: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, tool) in tools.iter() {
        servers.entry(tool.server()).or_default().push(name);
    }
    let mut text = format!(
        "Read what tools do and which arguments they take. The tools below can be used, but are listed by name only. \
         Look one up here first, by its name or with a few words on what you need, then call it with {USE_TOOL}."
    );
    for (server, names) in servers {
        text.push_str(&format!("\n\n{server}: {}", names.join(", ")));
    }
    text
}

/// The JSON Schema of the arguments of [`FIND_TOOLS`].
pub fn find_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "names": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Names from the list, for the definitions of exactly these tools."
            },
            "query": {
                "type": "string",
                "description": "Words for what a tool should do, when the name is not clear."
            }
        }
    })
}

/// What the model is told about [`USE_TOOL`].
pub fn use_description() -> String {
    format!("Call a tool that {FIND_TOOLS} lists. Look it up there first, to know its arguments.")
}

/// The JSON Schema of the arguments of [`USE_TOOL`].
pub fn use_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "description": "The name of the tool, as it is listed." },
            "arguments": { "type": "object", "description": "The arguments the definition of the tool asks for." }
        },
        "required": ["name", "arguments"]
    })
}

/// Answers a call of [`FIND_TOOLS`].
pub fn find_tools(tools: &OutsideTools, input: &Value) -> ToolResult {
    let names: Vec<&str> = match input.get("names") {
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).collect(),
        Some(Value::String(name)) => vec![name],
        _ => Vec::new(),
    };
    let query = input.get("query").and_then(Value::as_str).unwrap_or_default().trim();
    if names.is_empty() && query.is_empty() {
        return ToolResult::Error {
            message: "give `names` from the list, or a `query`".to_owned(),
        };
    }
    let (named, unknown): (Vec<_>, Vec<_>) = names
        .into_iter()
        .map(|name| tools.get(name).map(|tool| (name, tool)).ok_or(name))
        .partition(Result::is_ok);
    let mut found: Vec<(&str, &dyn OutsideTool)> = named.into_iter().flatten().collect();
    let ranked = rank(tools, query);
    let more = ranked.len().saturating_sub(MAX_DEFINITIONS);
    for (name, tool) in ranked.into_iter().take(MAX_DEFINITIONS) {
        if !found.iter().any(|(known, _)| *known == name) {
            found.push((name, tool));
        }
    }
    let unknown: Vec<&str> = unknown.into_iter().filter_map(Result::err).collect();
    if found.is_empty() {
        let what = if unknown.is_empty() {
            query.to_owned()
        } else {
            unknown.join(", ")
        };
        return ToolResult::Error {
            message: format!("no tool fits `{what}`; the description of {FIND_TOOLS} has the name of every tool"),
        };
    }
    let mut parts: Vec<String> = found.into_iter().map(definition).collect();
    if !unknown.is_empty() {
        parts.push(format!("There is no tool named {}.", unknown.join(", ")));
    }
    if more > 0 {
        parts.push(format!(
            "{more} more fit the query less well. Name one to read it, or use other words."
        ));
    }
    ToolResult::Ok {
        output: Value::String(parts.join("\n\n")),
    }
}

fn definition((name, tool): (&str, &dyn OutsideTool)) -> String {
    format!(
        "{name}\n{}\narguments: {}",
        tool.description().trim(),
        tool.input_schema()
    )
}

/// The tools a query fits, the best first. A word that few tools have counts for more.
fn rank<'a>(tools: &'a OutsideTools, query: &str) -> Vec<(&'a str, &'a dyn OutsideTool)> {
    let texts: Vec<(String, String)> = tools
        .iter()
        .map(|(name, tool)| (name.to_lowercase(), tool.description().to_lowercase()))
        .collect();
    let mut scores = vec![0.0; texts.len()];
    for word in words(query) {
        let weights: Vec<f64> = texts
            .iter()
            .map(
                |(name, description)| match (name.contains(&word), description.contains(&word)) {
                    (true, _) => NAME_WEIGHT,
                    (false, true) => 1.0,
                    (false, false) => 0.0,
                },
            )
            .collect();
        let having = weights.iter().filter(|weight| **weight > 0.0).count().max(1);
        let rarity = (1.0 + texts.len() as f64 / having as f64).ln();
        for (score, weight) in scores.iter_mut().zip(weights) {
            *score += weight * rarity;
        }
    }
    let mut ranked: Vec<_> = tools.iter().zip(scores).filter(|(_, score)| *score > 0.0).collect();
    ranked.sort_by(|(_, one), (_, other)| other.total_cmp(one));
    ranked.into_iter().map(|(tool, _)| tool).collect()
}

/// The words of a query, without the ending that would keep `issues` from finding `create_issue`.
fn words(query: &str) -> Vec<String> {
    query
        .split(|sign: char| !sign.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|word| word.chars().count() > 1)
        .map(|word| match word.strip_suffix('s') {
            Some(one) if one.chars().count() > 2 && !one.ends_with('s') => one.to_owned(),
            _ => word,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::pin::Pin;
    use std::sync::Arc;

    use ez_protocol::ToolResult;
    use serde_json::{Value, json};
    use tokio_util::sync::CancellationToken;

    use super::{find_description, find_tools};
    use crate::outside::{OutsideTool, OutsideTools};

    struct Named(&'static str, &'static str, &'static str);

    impl OutsideTool for Named {
        fn server(&self) -> &str {
            self.0
        }

        fn name(&self) -> &str {
            self.1
        }

        fn description(&self) -> &str {
            self.2
        }

        fn input_schema(&self) -> Value {
            json!({ "type": "object", "required": ["title"] })
        }

        fn run(&self, input: Value, _: CancellationToken) -> Pin<Box<dyn Future<Output = ToolResult> + Send + '_>> {
            Box::pin(std::future::ready(ToolResult::Ok { output: input }))
        }
    }

    fn tools() -> OutsideTools {
        let mut tools = OutsideTools::default();
        for (server, name, does) in [
            ("tracker", "create_issue", "Opens a new entry."),
            ("tracker", "list_issues", "Lists entries of a project."),
            ("tracker", "close_issue", "Closes an entry."),
            ("chat", "post_message", "Sends a message to a channel about an issue."),
            ("chat", "list_channels", "Lists channels."),
            ("chat", "add_reaction", "Reacts to a message."),
            ("chat", "issue_invite", "Invites a person."),
        ] {
            assert!(tools.add(Arc::new(Named(server, name, does))).is_ok());
        }
        tools
    }

    fn found(input: Value) -> String {
        match find_tools(&tools(), &input) {
            ToolResult::Ok {
                output: Value::String(text),
            } => text,
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn every_name_is_listed_by_its_server() {
        let text = find_description(&tools());
        assert!(
            text.contains("\n\nchat: chat__add_reaction, chat__issue_invite, "),
            "{text}"
        );
        assert!(text.contains("\n\ntracker: tracker__close_issue, "), "{text}");
        assert!(!text.contains("Opens a new entry."), "{text}");
    }

    #[test]
    fn a_name_gives_the_whole_definition_and_says_which_are_not_there() {
        let text = found(json!({ "names": ["chat__post_message", "chat__gone"] }));
        let schema = json!({ "type": "object", "required": ["title"] });
        let expected = format!(
            "chat__post_message\nSends a message to a channel about an issue.\narguments: {schema}\n\n\
             There is no tool named chat__gone."
        );
        assert_eq!(text, expected);
    }

    #[test]
    fn a_query_finds_the_tool_that_has_the_most_of_it() {
        assert!(found(json!({ "query": "create issues" })).starts_with("tracker__create_issue\n"));
        assert!(found(json!({ "query": "send a message" })).starts_with("chat__post_message\n"));
    }

    #[test]
    fn a_wide_query_says_how_many_more_there_are() {
        let text = found(json!({ "query": "tracker chat" }));
        assert_eq!(text.matches("\narguments: ").count(), 5, "{text}");
        assert!(text.contains("\n\n2 more fit the query less well."), "{text}");
    }

    #[test]
    fn nothing_found_and_nothing_asked_are_errors() {
        for input in [json!({ "query": "weather" }), json!({ "names": ["x"] }), json!({})] {
            assert!(
                matches!(find_tools(&tools(), &input), ToolResult::Error { .. }),
                "{input}"
            );
        }
    }
}
