//! The layer check: a workspace crate may use the crates its line in the table names, none of them in a layer above.

use std::collections::BTreeSet;
use std::process::{Command, ExitCode};

use crate::json::Json;

/// The layer of every crate named in `AGENTS.md` under "Layers", contracts at the bottom, and the crates of the
/// workspace it may use. A shorter list keeps a crate light: a window that uses `ez-client` carries no engine.
const TABLE: &[(&str, u8, &[&str])] = &[
    ("ez-protocol", 1, &[]),
    ("ez-models", 2, &["ez-protocol"]),
    ("ez-core", 2, &["ez-models", "ez-protocol", "ez-sandbox"]),
    ("ez-tools", 2, &["ez-protocol", "ez-sandbox"]),
    ("ez-sandbox", 2, &[]),
    ("ez-crew", 3, &["ez-core", "ez-protocol"]),
    ("ez-looks", 3, &["ez-core", "ez-protocol"]),
    ("ez-widgets", 3, &["ez-core", "ez-protocol"]),
    ("ez-memory", 3, &["ez-core", "ez-protocol"]),
    ("ez-skills", 3, &["ez-protocol", "ez-tools"]),
    ("ez-ext", 3, &["ez-core", "ez-protocol", "ez-sandbox", "ez-tools"]),
    ("ez-motion", 3, &[]),
    ("ez-lsp", 3, &["ez-core", "ez-protocol"]),
    ("ez-index", 3, &["ez-protocol"]),
    ("ez-bench", 3, &["ez-models", "ez-protocol"]),
    (
        "ez",
        4,
        &[
            "ez-browser",
            "ez-client",
            "ez-core",
            "ez-models",
            "ez-protocol",
            "ez-sandbox",
            "ez-server",
            "ez-skills",
            "ez-tools",
            "ez-tui",
        ],
    ),
    (
        "ez-tui",
        4,
        &["ez-client", "ez-core", "ez-models", "ez-motion", "ez-protocol"],
    ),
    ("ez-client", 4, &["ez-protocol", "ez-sandbox"]),
    ("ezcode", 4, &["ez-client", "ez-protocol"]),
    (
        "ez-server",
        4,
        &[
            "ez-client",
            "ez-core",
            "ez-crew",
            "ez-ext",
            "ez-index",
            "ez-lsp",
            "ez-memory",
            "ez-models",
            "ez-protocol",
            "ez-sandbox",
            "ez-skills",
            "ez-tools",
        ],
    ),
    ("ezcode", 4, &["ez-client", "ez-protocol"]),
    ("ez-browser", 4, &[]),
    ("ez-desktop", 4, &[]),
    ("ez-phone", 4, &[]),
    ("site", 4, &[]),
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

/// Lists every crate missing a layer and every dependency that points upward or is not in the table.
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
            } else if !uses(&package.name).contains(&dependency.as_str()) {
                problems.push(format!(
                    "{} may not use {dependency}: the table in {TABLE_FILE} says what it may",
                    package.name
                ));
            }
        }
    }
    problems
}

/// The layer the table gives a crate, if it has one.
fn layer(name: &str) -> Option<u8> {
    TABLE
        .iter()
        .find(|(crate_name, ..)| *crate_name == name)
        .map(|(_, layer, _)| *layer)
}

/// The crates the table lets a crate use.
fn uses(name: &str) -> &'static [&'static str] {
    TABLE
        .iter()
        .find(|(crate_name, ..)| *crate_name == name)
        .map_or(&[], |(.., uses)| uses)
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

#[cfg(test)]
mod tests {
    use super::{Package, TABLE, layer, packages, problems};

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
        assert!(problems(&[package("ez-skills", &["ez-tools"]), package("ez-tools", &[])]).is_empty());
        assert!(problems(&[package("ez-core", &["ez-protocol"])]).is_empty());
    }

    #[test]
    fn refuses_a_crate_the_table_does_not_name() {
        let found = problems(&[package("ez-client", &["ez-core"]), package("ez-core", &[])]);
        assert_eq!(
            found,
            vec!["ez-client may not use ez-core: the table in crates/xtask/src/layers.rs says what it may"]
        );
    }

    #[test]
    fn the_table_itself_never_points_upward() {
        for (name, from, uses) in TABLE {
            for used in *uses {
                assert!(layer(used).is_some_and(|to| to <= *from), "{name} uses {used}");
            }
        }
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
