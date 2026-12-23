//! The search tool's behaviour, on temporary directories.

use crate::support::{TempDir, assert_error, context, output};
use ez_protocol::ToolResult;
use ez_tools::{SearchTool, Tool};
use serde_json::{Value, json};

#[tokio::test]
async fn a_pattern_lists_each_file_then_its_numbered_lines() {
    let dir = TempDir::new("pattern");
    dir.file("a.txt", "one\ntwo\nneedle\nfour\n");
    dir.file("b.txt", "needle here\n");
    dir.file("c.rs", "nothing\n");
    let result = SearchTool
        .run(json!({ "pattern": "needle" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("a.txt\n3: needle\nb.txt\n1: needle here")
        }
    );
}

#[tokio::test]
async fn without_a_pattern_only_the_paths_of_the_glob_are_listed() {
    let dir = TempDir::new("paths");
    dir.file("a.txt", "x\n");
    dir.file("b.md", "x\n");
    dir.file("sub/c.txt", "x\n");
    let result = SearchTool.run(json!({ "glob": "*.txt" }), &context(&dir.path)).await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("a.txt\nsub/c.txt")
        }
    );
}

#[tokio::test]
async fn a_glob_that_starts_with_a_bang_leaves_files_out() {
    let dir = TempDir::new("negated-glob");
    dir.file("a.txt", "x\n");
    dir.file("b.md", "x\n");
    dir.file("sub/c.md", "x\n");
    let result = SearchTool.run(json!({ "glob": "!*.md" }), &context(&dir.path)).await;
    assert_eq!(result, ToolResult::Ok { output: json!("a.txt") });
}

#[tokio::test]
async fn a_path_narrows_the_search_to_a_directory() {
    let dir = TempDir::new("subdirectory");
    dir.file("top.txt", "needle\n");
    dir.file("sub/inner.txt", "needle\n");
    let result = SearchTool
        .run(json!({ "pattern": "needle", "path": "sub" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("sub/inner.txt\n1: needle")
        }
    );
}

#[tokio::test]
async fn a_path_naming_a_file_searches_only_that_file() {
    let dir = TempDir::new("one-file");
    dir.file("a.txt", "needle\n");
    dir.file("b.txt", "needle\n");
    let result = SearchTool
        .run(json!({ "pattern": "needle", "path": "b.txt" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("b.txt\n1: needle")
        }
    );
}

#[tokio::test]
async fn a_pattern_is_matched_line_by_line_and_case_sensitively() {
    let dir = TempDir::new("case");
    dir.file("notes.txt", "Needle\nneedle x needle\na\nneedle\n");
    let result = SearchTool
        .run(json!({ "pattern": "^needle$" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("notes.txt\n4: needle")
        }
    );
    let result = SearchTool
        .run(json!({ "pattern": "needle x" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("notes.txt\n2: needle x needle")
        }
    );
}

#[tokio::test]
async fn nothing_found_is_no_matches() {
    let dir = TempDir::new("nothing");
    dir.file("notes.txt", "text\n");
    let result = SearchTool
        .run(json!({ "pattern": "absent" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("no matches")
        }
    );
    let result = SearchTool.run(json!({ "glob": "*.md" }), &context(&dir.path)).await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("no matches")
        }
    );
}

#[tokio::test]
async fn the_same_search_twice_gives_the_same_answer_in_path_order() {
    let dir = TempDir::new("ordered");
    for name in ["b.txt", "a.txt", "sub/c.txt", "sub/a.txt", "z/d.txt"] {
        dir.file(name, "needle\n");
    }
    let call = || json!({ "pattern": "needle" });
    let first = SearchTool.run(call(), &context(&dir.path)).await;
    let second = SearchTool.run(call(), &context(&dir.path)).await;
    assert_eq!(first, second);
    let expected = "a.txt\n1: needle\nb.txt\n1: needle\nsub/a.txt\n1: needle\nsub/c.txt\n1: needle\nz/d.txt\n1: needle";
    assert_eq!(
        first,
        ToolResult::Ok {
            output: json!(expected)
        }
    );
}

#[tokio::test]
async fn ignore_files_are_honoured_outside_a_git_repository() {
    let dir = TempDir::new("ignore");
    dir.file(".gitignore", "ignored.txt\n");
    dir.file(".ignore", "quiet.txt\n");
    dir.file("ignored.txt", "needle\n");
    dir.file("quiet.txt", "needle\n");
    dir.file("kept.txt", "needle\n");
    let result = SearchTool
        .run(json!({ "pattern": "needle" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("kept.txt\n1: needle")
        }
    );
}

#[tokio::test]
async fn a_glob_does_not_bring_ignored_files_back() {
    let dir = TempDir::new("ignore-glob");
    dir.file(".gitignore", "node_modules/\n.env\n");
    dir.file("node_modules/dep/index.js", "needle\n");
    dir.file(".env", "needle\n");
    dir.file("src/main.js", "needle\n");
    for glob in ["**/*", "**", ".env"] {
        let input = json!({ "pattern": "needle", "glob": glob });
        let result = SearchTool.run(input, &context(&dir.path)).await;
        let expected = if glob == ".env" {
            "no matches"
        } else {
            "src/main.js\n1: needle"
        };
        assert_eq!(output(&result), expected, "{glob}");
    }
}

#[tokio::test]
async fn hidden_files_are_searched_and_git_is_not() {
    let dir = TempDir::new("hidden");
    dir.file(".hidden.txt", "needle\n");
    dir.file(".git/config", "needle\n");
    dir.file(".git/objects/note", "needle\n");
    let result = SearchTool
        .run(json!({ "pattern": "needle" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!(".hidden.txt\n1: needle")
        }
    );
}

#[cfg(unix)]
#[tokio::test]
async fn links_are_not_followed() {
    let dir = TempDir::new("links");
    let target = dir.file("real/notes.txt", "needle\n");
    let linked = std::os::unix::fs::symlink(&target, dir.path.join("link.txt"));
    assert!(linked.is_ok(), "cannot link link.txt: {linked:?}");
    let result = SearchTool
        .run(json!({ "pattern": "needle" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("real/notes.txt\n1: needle")
        }
    );
}

#[tokio::test]
async fn binary_files_are_skipped() {
    let dir = TempDir::new("binary");
    dir.file("image.bin", b"\0needle\n".as_slice());
    dir.file("notes.txt", "needle\n");
    let result = SearchTool
        .run(json!({ "pattern": "needle" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("notes.txt\n1: needle")
        }
    );
}

#[tokio::test]
async fn at_most_two_hundred_matching_lines_are_returned() {
    let dir = TempDir::new("many-lines");
    let body = (1..=210).map(|_| "needle").collect::<Vec<_>>().join("\n");
    dir.file("many.txt", body);
    let result = SearchTool
        .run(json!({ "pattern": "needle" }), &context(&dir.path))
        .await;
    let text = output(&result);
    assert!(text.starts_with("many.txt\n1: needle\n2: needle\n"), "{text}");
    assert!(
        text.ends_with("\n200: needle\n200 shown, 10 left out; narrow the search"),
        "{text}"
    );
}

#[tokio::test]
async fn at_most_five_hundred_paths_are_returned() {
    let dir = TempDir::new("many-files");
    for number in 1..=501 {
        dir.file(&format!("f{number:04}.txt"), "needle\n");
    }
    let result = SearchTool.run(json!({ "glob": "*.txt" }), &context(&dir.path)).await;
    let text = output(&result);
    assert!(text.starts_with("f0001.txt\nf0002.txt\n"), "{text}");
    assert!(
        text.ends_with("f0500.txt\n500 shown, 1 left out; narrow the search"),
        "{text}"
    );
}

#[tokio::test]
async fn a_long_matching_line_is_cut() {
    let dir = TempDir::new("long-line");
    dir.file("long.txt", format!("needle{}\n", "x".repeat(300)));
    let result = SearchTool
        .run(json!({ "pattern": "needle" }), &context(&dir.path))
        .await;
    let expected = format!("long.txt\n1: needle{}…", "x".repeat(293));
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!(expected)
        }
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_file_that_cannot_be_read_is_counted() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("unreadable");
    dir.file("kept.txt", "needle\n");
    let locked = dir.file("locked.txt", "needle\n");
    let changed = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000));
    assert!(changed.is_ok(), "cannot lock {}: {changed:?}", locked.display());
    if std::fs::read(&locked).is_ok() {
        // A privileged test user reads the file anyway, so there is nothing to count.
        return;
    }
    let result = SearchTool
        .run(json!({ "pattern": "needle" }), &context(&dir.path))
        .await;
    assert_eq!(
        result,
        ToolResult::Ok {
            output: json!("kept.txt\n1: needle\n1 path could not be read")
        }
    );
}

#[tokio::test]
async fn a_missing_path_is_an_error() {
    let dir = TempDir::new("missing-path");
    let result = SearchTool
        .run(json!({ "pattern": "x", "path": "gone" }), &context(&dir.path))
        .await;
    assert_error(&result, "cannot read gone");
}

#[tokio::test]
async fn a_path_outside_the_project_is_an_error() {
    let root = TempDir::new("outside-path");
    root.file("secret.txt", "needle\n");
    let project = root.dir("project");
    let absolute = root.path.join("secret.txt").to_string_lossy().into_owned();
    for path in ["../secret.txt", absolute.as_str()] {
        let result = SearchTool
            .run(json!({ "pattern": "x", "path": path }), &context(&project))
            .await;
        assert_error(&result, "is outside the project directory");
    }
}

#[tokio::test]
async fn a_pattern_that_does_not_parse_is_an_error() {
    let dir = TempDir::new("bad-pattern");
    let result = SearchTool.run(json!({ "pattern": "a(" }), &context(&dir.path)).await;
    assert_error(&result, "the pattern a( does not parse");
}

#[tokio::test]
async fn a_glob_that_does_not_parse_is_an_error() {
    let dir = TempDir::new("bad-glob");
    let result = SearchTool.run(json!({ "glob": "[abc" }), &context(&dir.path)).await;
    assert_error(&result, "the glob [abc does not parse");
}

#[tokio::test]
async fn a_call_with_neither_a_pattern_nor_a_glob_is_an_error() {
    let dir = TempDir::new("empty-call");
    let result = SearchTool.run(json!({ "path": "src" }), &context(&dir.path)).await;
    assert_error(&result, "pattern or a glob");
}

#[tokio::test]
async fn a_cancelled_call_is_an_error() {
    let dir = TempDir::new("cancelled");
    dir.file("notes.txt", "needle\n");
    let ctx = context(&dir.path);
    ctx.cancel.cancel();
    let result = SearchTool.run(json!({ "pattern": "needle" }), &ctx).await;
    assert_error(&result, "the call was cancelled");
}

#[tokio::test]
async fn a_call_with_an_unknown_argument_is_an_error() {
    let dir = TempDir::new("unknown-argument");
    let result = SearchTool
        .run(json!({ "pattern": "x", "depth": 2 }), &context(&dir.path))
        .await;
    assert_error(&result, "unknown field");
}

#[test]
fn the_schema_describes_the_arguments() {
    let schema = SearchTool.input_schema();
    let properties = &schema["properties"];
    for argument in ["pattern", "path", "glob"] {
        assert!(
            matches!(properties.get(argument), Some(Value::Object(_))),
            "{argument} is missing from {schema}"
        );
    }
    assert!(schema.get("required").is_none(), "{schema}");
}

#[tokio::test]
async fn a_closed_file_is_passed_over() {
    let dir = TempDir::new("search-closed");
    dir.file("keys/live.txt", "token = 1\n");
    dir.file("src/a.txt", "token = 2\n");
    let mut ctx = context(&dir.path);
    ctx.closed = ez_tools::ClosedFiles::new(|path| path.starts_with("keys/"));
    let matches = SearchTool.run(json!({ "pattern": "token" }), &ctx).await;
    assert_eq!(output(&matches), "src/a.txt\n1: token = 2");
    let names = SearchTool.run(json!({ "glob": "**/*.txt" }), &ctx).await;
    assert_eq!(output(&names), "src/a.txt");
}
