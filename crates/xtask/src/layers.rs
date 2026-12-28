//! The layer check: a workspace crate may depend on its own layer or on any layer below it.

use std::collections::{BTreeMap, BTreeSet};
use std::process::{Command, ExitCode};

/// The layer of every crate named in `AGENTS.md` under "Layers", contracts at the bottom.
const TABLE: &[(&str, u8)] = &[
    ("ez-protocol", 1),
    ("ez-models", 2),
    ("ez-core", 2),
    ("ez-tools", 2),
    ("ez-sandbox", 2),
    ("ez-crew", 3),
    ("ez-memory", 3),
    ("ez-skills", 3),
    ("ez-ext", 3),
    ("ez-motion", 3),
    ("ez-lsp", 3),
    ("ez-index", 3),
    ("ez-bench", 3),
    ("ez", 4),
    ("ez-tui", 4),
    ("ez-client", 4),
    ("ez-server", 4),
    ("ez-browser", 4),
    ("ez-desktop", 4),
    ("ez-phone", 4),
    ("site", 4),
];

/// The file a crate missing from the table is added to.
const TABLE_FILE: &str = "crates/xtask/src/layers.rs";

/// Runs the check over the workspace and prints one line per crate in the wrong place.
pub fn run() -> ExitCode {
    let problems = match workspace_problems() {
        Ok(problems) => problems,
        Err(message) => {
            eprintln!("layers: {message}");
            return ExitCode::FAILURE;
        }
    };
    if problems.is_empty() {
        println!("layers: every dependency points down");
        return ExitCode::SUCCESS;
    }
    for problem in &problems {
        println!("{problem}");
    }
    ExitCode::FAILURE
}

/// One workspace crate, with the names it depends on.
struct Package {
    name: String,
    dependencies: Vec<String>,
}

/// Reads the workspace's crates from `cargo metadata`, then checks every edge between them.
fn workspace_problems() -> Result<Vec<String>, String> {
    let output = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|error| format!("could not start cargo metadata: {error}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!("cargo metadata failed: {}", reason.trim()));
    }
    let text = String::from_utf8(output.stdout).map_err(|error| format!("cargo metadata is not UTF-8: {error}"))?;
    Ok(problems(&packages(&text)?))
}

/// Lists every crate missing a layer and every dependency that points upward.
fn problems(packages: &[Package]) -> Vec<String> {
    let workspace: BTreeSet<&str> = packages.iter().map(|package| package.name.as_str()).collect();
    let mut problems = Vec::new();
    for package in packages.iter().filter(|package| package.name != "xtask") {
        if layer(&package.name).is_none() {
            problems.push(format!(
                "{} has no layer: add it to the table in {TABLE_FILE}",
                package.name
            ));
        }
    }
    for package in packages {
        let Some(from) = layer(&package.name) else {
            continue;
        };
        for dependency in &package.dependencies {
            if !workspace.contains(dependency.as_str()) {
                continue;
            }
            let Some(to) = layer(dependency) else {
                continue;
            };
            if to > from {
                problems.push(format!("{} ({from}) depends on {dependency} ({to})", package.name));
            }
        }
    }
    problems
}

/// The layer the table gives a crate, if it has one.
fn layer(name: &str) -> Option<u8> {
    TABLE
        .iter()
        .find(|(crate_name, _)| *crate_name == name)
        .map(|(_, layer)| *layer)
}

/// Reads the package names and their dependency names from `cargo metadata` output.
fn packages(json: &str) -> Result<Vec<Package>, String> {
    let Json::Object(root) = Json::parse(json)? else {
        return Err("cargo metadata did not print an object".to_string());
    };
    let Some(Json::Array(entries)) = root.get("packages") else {
        return Err("cargo metadata printed no packages".to_string());
    };
    entries
        .iter()
        .map(|entry| {
            let Json::Object(fields) = entry else {
                return Err("cargo metadata printed a package that is not an object".to_string());
            };
            let Some(Json::String(name)) = fields.get("name") else {
                return Err("cargo metadata printed a package without a name".to_string());
            };
            let mut dependencies = Vec::new();
            if let Some(Json::Array(list)) = fields.get("dependencies") {
                for dependency in list {
                    let Json::Object(fields) = dependency else {
                        return Err("cargo metadata printed a dependency that is not an object".to_string());
                    };
                    let Some(Json::String(name)) = fields.get("name") else {
                        return Err("cargo metadata printed a dependency without a name".to_string());
                    };
                    dependencies.push(name.clone());
                }
            }
            Ok(Package {
                name: name.clone(),
                dependencies,
            })
        })
        .collect()
}

/// A JSON value, read only as deep as `cargo metadata` needs.
#[derive(Debug, PartialEq)]
enum Json {
    Null,
    Bool,
    Number,
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    /// Parses one JSON document, refusing anything trailing it.
    fn parse(text: &str) -> Result<Json, String> {
        let mut reader = Reader {
            bytes: text.as_bytes(),
            at: 0,
        };
        let value = reader.value()?;
        reader.whitespace();
        if reader.at == reader.bytes.len() {
            return Ok(value);
        }
        Err(format!("unexpected text after the document at byte {}", reader.at))
    }
}

/// A cursor over the bytes of one JSON document.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// Reads one value and leaves the cursor after it.
    fn value(&mut self) -> Result<Json, String> {
        self.whitespace();
        match self.peek()? {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => self.string().map(Json::String),
            b't' => self.literal("true", Json::Bool),
            b'f' => self.literal("false", Json::Bool),
            b'n' => self.literal("null", Json::Null),
            b'-' | b'0'..=b'9' => self.number(),
            other => Err(format!("unexpected {:?} at byte {}", other as char, self.at)),
        }
    }

    /// Reads an object into its fields.
    fn object(&mut self) -> Result<Json, String> {
        self.at += 1;
        let mut fields = BTreeMap::new();
        self.whitespace();
        if self.bytes.get(self.at) == Some(&b'}') {
            self.at += 1;
            return Ok(Json::Object(fields));
        }
        loop {
            self.whitespace();
            let key = self.string()?;
            self.whitespace();
            self.expect(b':')?;
            let value = self.value()?;
            fields.insert(key, value);
            self.whitespace();
            match self.peek()? {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    return Ok(Json::Object(fields));
                }
                other => return Err(format!("unexpected {:?} at {} in an object", other as char, self.at)),
            }
        }
    }

    /// Reads an array into its values.
    fn array(&mut self) -> Result<Json, String> {
        self.at += 1;
        let mut values = Vec::new();
        self.whitespace();
        if self.bytes.get(self.at) == Some(&b']') {
            self.at += 1;
            return Ok(Json::Array(values));
        }
        loop {
            values.push(self.value()?);
            self.whitespace();
            match self.peek()? {
                b',' => self.at += 1,
                b']' => {
                    self.at += 1;
                    return Ok(Json::Array(values));
                }
                other => return Err(format!("unexpected {:?} at {} in an array", other as char, self.at)),
            }
        }
    }

    /// Reads a quoted string, decoding the escapes JSON defines.
    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut text = Vec::new();
        loop {
            let byte = self.peek()?;
            self.at += 1;
            match byte {
                b'"' => return String::from_utf8(text).map_err(|error| format!("a string is not UTF-8: {error}")),
                b'\\' => {
                    let escape = self.peek()?;
                    self.at += 1;
                    match escape {
                        b'"' | b'\\' | b'/' => text.push(escape),
                        b'b' => text.push(0x08),
                        b'f' => text.push(0x0c),
                        b'n' => text.push(b'\n'),
                        b'r' => text.push(b'\r'),
                        b't' => text.push(b'\t'),
                        b'u' => {
                            let mut encoded = [0; 4];
                            text.extend_from_slice(self.hex4()?.encode_utf8(&mut encoded).as_bytes());
                        }
                        other => return Err(format!("unknown escape \\{} at byte {}", other as char, self.at)),
                    }
                }
                other => text.push(other),
            }
        }
    }

    /// Reads the four hex digits of a \u escape as the character they name.
    fn hex4(&mut self) -> Result<char, String> {
        let mut code = 0;
        for _ in 0..4 {
            let digit = self.peek()?;
            self.at += 1;
            let value = (digit as char)
                .to_digit(16)
                .ok_or_else(|| format!("{:?} where a hex digit belongs", digit as char))?;
            code = code * 16 + value;
        }
        char::from_u32(code).ok_or_else(|| format!("\\u{code:04X} is not a character"))
    }

    /// Reads a number, keeping only that it is well formed.
    fn number(&mut self) -> Result<Json, String> {
        while let Some(&byte) = self.bytes.get(self.at) {
            if !byte.is_ascii_digit() && !matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E') {
                break;
            }
            self.at += 1;
        }
        Ok(Json::Number)
    }

    /// Reads one of the bare words, which must match exactly.
    fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            return Ok(value);
        }
        Err(format!("expected {word} at byte {}", self.at))
    }

    /// The next byte, or an error when the document ended before the value did.
    fn peek(&self) -> Result<u8, String> {
        self.bytes
            .get(self.at)
            .copied()
            .ok_or_else(|| "the document ended early".to_string())
    }

    /// Skips the whitespace JSON allows between values.
    fn whitespace(&mut self) {
        while let Some(&byte) = self.bytes.get(self.at) {
            if !matches!(byte, b' ' | b'\n' | b'\r' | b'\t') {
                break;
            }
            self.at += 1;
        }
    }

    /// Consumes one expected byte.
    fn expect(&mut self, wanted: u8) -> Result<(), String> {
        if self.peek()? == wanted {
            self.at += 1;
            return Ok(());
        }
        Err(format!("expected {:?} at byte {}", wanted as char, self.at))
    }
}

#[cfg(test)]
mod tests {
    use super::{Package, packages, problems};

    fn package(name: &str, dependencies: &[&str]) -> Package {
        Package {
            name: name.to_string(),
            dependencies: dependencies.iter().map(|name| name.to_string()).collect(),
        }
    }

    #[test]
    fn refuses_an_upward_edge() {
        let found = problems(&[package("ez-tools", &["ez-crew"]), package("ez-crew", &[])]);
        assert_eq!(found, vec!["ez-tools (2) depends on ez-crew (3)"]);
    }

    #[test]
    fn allows_edges_at_the_same_layer_or_below() {
        assert!(problems(&[package("ez-tools", &["ez-models"])]).is_empty());
        assert!(problems(&[package("ez-core", &["ez-protocol"])]).is_empty());
    }

    #[test]
    fn names_a_crate_missing_from_the_table() {
        let found = problems(&[package("ez-scratch", &[])]);
        assert_eq!(
            found,
            vec!["ez-scratch has no layer: add it to the table in crates/xtask/src/layers.rs"]
        );
    }

    #[test]
    fn ignores_dependencies_outside_the_workspace() {
        assert!(problems(&[package("ez-core", &["serde"])]).is_empty());
    }

    #[test]
    fn reads_packages_from_metadata() {
        let json = r#"{"packages":[{"name":"ez-core","dependencies":[{"name":"ez-protocol","kind":null}]}]}"#;
        let found = packages(json).unwrap_or_default();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "ez-core");
        assert_eq!(found[0].dependencies, vec!["ez-protocol"]);
    }

    #[test]
    fn refuses_metadata_without_packages() {
        assert!(packages("{").is_err());
        assert!(packages("{}").is_err());
    }
}
