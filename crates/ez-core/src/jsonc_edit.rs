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

/// Takes out the value at `keys` with its key, and the comment behind it on the same line. Without such a value the
/// text stays as it is. Fails on text that is not a JSONC object.
pub(crate) fn remove(text: &str, keys: &[String]) -> Result<String, String> {
    let Some((last, parents)) = keys.split_last() else {
        return Err("no key to remove".to_owned());
    };
    let mut open = skip_blank(text, 0);
    if open >= text.len() {
        return Ok(text.to_owned());
    }
    for key in parents {
        match read_object(text, open)?.find(key) {
            Some(found) if text[found.clone()].starts_with('{') => open = found.start,
            _ => return Ok(text.to_owned()),
        }
    }
    let object = read_object(text, open)?;
    let Some(at) = object.members.iter().rposition(|member| member.key == *last) else {
        return Ok(text.to_owned());
    };
    Ok(cut(text, &object, at))
}

/// The text without the member at `at`, and without the comma that would be left over.
fn cut(text: &str, object: &Object, at: usize) -> String {
    let member = &object.members[at];
    let comma = skip_blank(text, member.value.end);
    let has_comma = text[comma..].starts_with(',');
    let mut end = if has_comma { comma + 1 } else { member.value.end };
    let mut before = text[..member.start].to_owned();
    if !has_comma && at > 0 {
        let after_last = object.members[at - 1].value.end;
        let comma = skip_blank(text, after_last);
        if text[comma..].starts_with(',') {
            before.remove(comma);
        }
    }
    let line = before.rfind('\n').map_or(0, |line| line + 1);
    let rest = &text[end..];
    let rest = &rest[..rest.find('\n').map_or(rest.len(), |line| line + 1)];
    let is_alone = rest.trim_start().is_empty() || rest.trim_start().starts_with("//");
    if before[line..].trim().is_empty() && is_alone {
        before.truncate(line);
        end += rest.len();
    } else {
        end += rest.len() - rest.trim_start_matches([' ', '\t']).len();
    }
    before + &text[end..]
}

struct Object {
    open: usize,
    members: Vec<Member>,
}

struct Member {
    key: String,
    start: usize,
    value: Range<usize>,
}

impl Object {
    fn find(&self, key: &str) -> Option<Range<usize>> {
        let found = self.members.iter().rev().find(|member| member.key == key);
        found.map(|member| member.value.clone())
    }
}

fn put(text: &str, object: &Object, found: Option<Range<usize>>, key: &str, value: &Value) -> String {
    if let Some(range) = found {
        return format!("{}{value}{}", &text[..range.start], &text[range.end..]);
    }
    let member = format!("{}: {value}", Value::from(key));
    let Some(last) = object.members.last().map(|member| &member.value) else {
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
                members.push(Member {
                    key,
                    start: at,
                    value: start..end,
                });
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
    use super::{remove, set};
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
    fn a_removed_key_takes_its_line_and_nothing_else() {
        let keys = |path: &str| path.split('.').map(str::to_owned).collect::<Vec<String>>();
        let without = |text: &str, path: &str| remove(text, &keys(path)).unwrap_or_else(|error| error);
        let text = "{\n  // mine\n  \"a\": 1, // one\n  \"b\": {\n    \"c\": [2, 3] // two\n  }\n}\n";
        assert_eq!(without(text, "a"), text.replace("  \"a\": 1, // one\n", ""));
        assert_eq!(without(text, "b.c"), text.replace("    \"c\": [2, 3] // two\n", ""));
        let last = "{\n  // mine\n  \"a\": 1 // one\n}\n";
        assert_eq!(without(text, "b"), last);
        for absent in ["d", "a.b", "d.e"] {
            assert_eq!(without(text, absent), text);
        }
        assert_eq!(without("{\"a\": 1, \"b\": 2, \"c\": 3}", "b"), "{\"a\": 1, \"c\": 3}");
        assert_eq!(without("{\"a\": 1, \"b\": 2}", "b"), "{\"a\": 1 }");
        assert_eq!(without("{\"a\": 1}", "a"), "{}");
        assert_eq!(without("", "a"), "");
    }

    #[test]
    fn a_broken_file_is_left_alone() {
        let key = ["look".to_owned()];
        for text in ["[1]", "{ look: 1 }", "{ \"look\" }", "{ \"look\": \"void\""] {
            assert!(set(text, &key, &json!("mono")).is_err(), "{text}");
        }
    }
}
