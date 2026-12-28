//! The call a model means when it calls a tool through `use_tool`.

use serde_json::{Value, json};

/// The tool a model calls another one with, when its list has only the names.
const USE_TOOL: &str = "use_tool";

/// Puts the tool and the arguments inside a call of `use_tool` in its place, so rules, hooks and the user see what
/// is called. A call that does not say both stays as it is.
pub(crate) fn unwrap_call(name: &mut String, input: &mut Value) {
    if name != USE_TOOL {
        return;
    }
    let Some(tool) = input.get("name").and_then(Value::as_str) else {
        return;
    };
    let arguments = match input.get("arguments") {
        None | Some(Value::Null) => json!({}),
        // Some models write the arguments as text.
        Some(Value::String(text)) => serde_json::from_str(text).unwrap_or_default(),
        Some(arguments) => arguments.clone(),
    };
    if arguments.is_object() {
        *name = tool.to_owned();
        *input = arguments;
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::unwrap_call;

    fn unwrapped(name: &str, mut input: Value) -> (String, Value) {
        let mut name = name.to_owned();
        unwrap_call(&mut name, &mut input);
        (name, input)
    }

    #[test]
    fn the_tool_inside_takes_the_place_of_the_call() {
        let inside = ("lab__echo".to_owned(), json!({ "a": 1 }));
        for arguments in [json!({ "a": 1 }), json!("{\"a\": 1}")] {
            let call = json!({ "name": "lab__echo", "arguments": arguments });
            assert_eq!(unwrapped("use_tool", call), inside);
        }
        let bare = unwrapped("use_tool", json!({ "name": "lab__echo" }));
        assert_eq!(bare, ("lab__echo".to_owned(), json!({})));
    }

    #[test]
    fn other_calls_and_calls_that_say_too_little_stay() {
        let own = json!({ "name": "lab__echo", "arguments": {} });
        assert_eq!(unwrapped("skill", own.clone()), ("skill".to_owned(), own));
        for input in [
            json!({}),
            json!({ "name": "lab__echo", "arguments": [1] }),
            json!({ "name": "a", "arguments": "x" }),
        ] {
            assert_eq!(unwrapped("use_tool", input.clone()), ("use_tool".to_owned(), input));
        }
    }
}
