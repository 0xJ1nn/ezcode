//! Changes one value in JSONC text and leaves everything else, comments included, as it was written.

use std::ops::Range;

use serde_json::Value;

/// Sets the value at `keys`, adding the keys that are missing. Fails on text that is not a JSONC object.
pub(crate) fn set(text: &str, keys: &[String], value: &Value) -> Result<String, String> {
    let Some((last, parents)) = keys.split_last() else {
        return Err("no key to set".to_owned());
    };
    let start = skip_blank(text, 0);
    if start >= text.len() {
        return set(&format!("{text}{{\n}}\n"), keys, value);
    }
    let mut open = start;
    for (depth, key) in parents.iter().enumerate() {
        let object = read_object(text, open)?;
        match object.find(key) {
            Some(found) if text[found.clone()].starts_with('{') => open = found.start,
            found => {
                let nested = keys[depth + 1..].iter().rev().fold(value.clone(), |inner, key| {
                    Value::Object([(key.clone(), inner)].into_iter().collect())
                });
                return Ok(put(text, &object, found, key, &nested));
            }
        }
    }
    let object = read_object(text, open)?;
    let found = object.find(last);
    Ok(put(text, &object, found, last, value))
}

struct Object {
    open: usize,
    members: Vec<(String, Range<usize>)>,
}

impl Object {
    fn find(&self, key: &str) -> Option<Range<usize>> {
        let found = self.members.iter().rev().find(|(name, _)| name == key);
        found.map(|(_, value)| value.clone())
    }
}

fn put(text: &str, object: &Object, found: Option<Range<usize>>, key: &str, value: &Value) -> String {
    if let Some(range) = found {
        return format!("{}{value}{}", &text[..range.start], &text[range.end..]);
    }
    let member = format!("{}: {value}", Value::from(key));
    let Some((_, last)) = object.members.last() else {
        let (before, after) = text.split_at(object.open + 1);
        let indent = indent_of(text, object.open);
        let close = if after.trim_start_matches([' ', '\t']).starts_with(['\n', '\r']) {
            String::new()
        } else {
            format!("\n{indent}")
        };
        return format!("{before}\n{indent}  {member}{close}{after}");
    };
    let (before, after) = text.split_at(last.end);
    let line = after.find('\n').unwrap_or(after.len());
    let blank = skip_blank(after, 0);
    let has_comma = after[blank..].starts_with(',');
    let comma = if has_comma { "" } else { "," };
    // On its own line, the new member goes after the comment that belongs to the last one.
    if after[..line].contains('}') {
        return format!("{before}, {member}{after}");
    }
    let line = if has_comma { line.max(blank + 1) } else { line };
    let indent = indent_of(text, last.start);
    format!("{before}{comma}{}\n{indent}{member}{}", &after[..line], &after[line..])
}

fn indent_of(text: &str, at: usize) -> &str {
    let start = text[..at].rfind('\n').map_or(0, |line| line + 1);
    let line = &text[start..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

fn read_object(text: &str, open: usize) -> Result<Object, String> {
    if !text[open..].starts_with('{') {
        return Err("the file is not a JSON object".to_owned());
    }
    let mut members = Vec::new();
    let mut at = open + 1;
    loop {
        at = skip_blank(text, at);
        match text.as_bytes().get(at) {
            Some(b'}') => return Ok(Object { open, members }),
            Some(b',') => at += 1,
            Some(b'"') => {
                let end = skip_string(text, at);
                let key: String = serde_json::from_str(&text[at..end]).map_err(|error| error.to_string())?;
                let colon = skip_blank(text, end);
                if text.as_bytes().get(colon) != Some(&b':') {
                    return Err(format!("no value for {key}"));
                }
                let start = skip_blank(text, colon + 1);
                let end = skip_value(text, start);
                if end == start {
                    return Err(format!("no value for {key}"));
                }
                members.push((key, start..end));
                at = end;
            }
            _ => return Err("the file is not valid JSON with comments".to_owned()),
        }
    }
}

/// Past spaces and comments.
fn skip_blank(text: &str, mut at: usize) -> usize {
    loop {
        let rest = &text[at..];
        let trimmed = rest.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}');
        at += rest.len() - trimmed.len();
        let skipped = if trimmed.starts_with("//") {
            trimmed.find('\n')
        } else if trimmed.starts_with("/*") {
            trimmed.find("*/").map(|end| end + 2)
        } else {
            return at;
        };
        at += skipped.unwrap_or(trimmed.len());
    }
}

/// Past the string that opens at `at`.
fn skip_string(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let mut end = at + 1;
    while end < bytes.len() {
        match bytes[end] {
            b'\\' => end += 2,
            b'"' => return end + 1,
            _ => end += 1,
        }
    }
    bytes.len()
}

fn skip_value(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let (mut end, mut depth) = (at, 0_usize);
    while end < bytes.len() {
        match bytes[end] {
            b'"' => end = skip_string(text, end),
            b'{' | b'[' => {
                depth += 1;
                end += 1;
            }
            b'}' | b']' if depth == 0 => return end,
            b'}' | b']' => {
                depth -= 1;
                end += 1;
            }
            b',' if depth == 0 => return end,
            b'/' if depth > 0 => end = skip_blank(text, end).max(end + 1),
            b'/' => return end,
            byte if depth == 0 && byte.is_ascii_whitespace() => return end,
            _ => end += 1,
        }
        if depth == 0 {
            let closed = matches!(bytes[end - 1], b'"' | b'}' | b']');
            if closed {
                return end;
            }
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::set;
    use crate::jsonc::strip_jsonc;
    use serde_json::{Value, json};

    fn change(text: &str, path: &str, value: Value) -> String {
        let keys: Vec<String> = path.split('.').map(str::to_owned).collect();
        let changed = set(text, &keys, &value).unwrap_or_else(|error| error);
        let read: Result<Value, _> = serde_json::from_str(&strip_jsonc(&changed));
        let pointer = format!("/{}", keys.join("/"));
        assert_eq!(
            read.ok().as_ref().and_then(|read| read.pointer(&pointer)),
            Some(&value),
            "{changed}"
        );
        changed
    }

    #[test]
    fn only_the_value_changes() {
        let text = "{\n  // my look\n  \"look\": \"void\", // keep\n  \"mouse\": true,\n}\n";
        assert_eq!(change(text, "look", json!("mono")), text.replace("void", "mono"));
        assert_eq!(change(text, "mouse", json!(false)), text.replace("true", "false"));
    }

    #[test]
    fn a_new_key_goes_last_and_comments_stay_with_their_keys() {
        assert_eq!(
            change("{\n  \"look\": \"void\" // mine\n}\n", "mouse", json!(true)),
            "{\n  \"look\": \"void\", // mine\n  \"mouse\": true\n}\n"
        );
        assert_eq!(
            change("{\n  \"look\": \"void\", // mine\n}\n", "mouse", json!(true)),
            "{\n  \"look\": \"void\", // mine\n  \"mouse\": true\n}\n"
        );
    }

    #[test]
    fn missing_parents_are_added() {
        assert_eq!(change("", "look", json!("mono")), "{\n  \"look\": \"mono\"\n}\n");
        change("// only a comment\n", "styles.tabs", json!("boxes"));
        change("{}", "styles.tabs", json!("boxes"));
        change("{ \"a\": 1 }", "styles.tabs", json!("boxes"));
        change("{\"styles\": {\"bar\": \"chips\"}}", "styles.tabs", json!("boxes"));
        change("{\"styles\": {}}", "styles.tabs", json!("boxes"));
        change("{\"styles\": null}", "styles.tabs", json!("boxes"));
    }

    #[test]
    fn braces_and_quotes_inside_values_are_not_structure() {
        let text = "{ \"allow\": [\"echo \\\"}\\\"\", \"a//b\"], /* } */ \"look\": \"void\" }";
        assert_eq!(change(text, "look", json!("mono")), text.replace("void", "mono"));
    }

    #[test]
    fn a_broken_file_is_left_alone() {
        let key = ["look".to_owned()];
        for text in ["[1]", "{ look: 1 }", "{ \"look\" }", "{ \"look\": \"void\""] {
            assert!(set(text, &key, &json!("mono")).is_err(), "{text}");
        }
    }
}
