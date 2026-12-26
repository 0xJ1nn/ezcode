//! Each tool's behaviour through its public API, on temporary directories.

mod edit;
#[cfg(target_os = "macos")]
mod fenced;
mod git;
mod read;
mod search;
#[cfg(unix)]
mod shell;
mod support;
mod web;
mod write;

#[test]
fn every_tool_schema_is_an_object() {
    use ez_tools::{EditTool, GitTool, ReadTool, SearchTool, TodoTool, Tool, WebTool, WriteTool};

    let tools: Vec<(&str, serde_json::Value)> = vec![
        ("read", ReadTool.input_schema()),
        ("write", WriteTool.input_schema()),
        ("edit", EditTool.input_schema()),
        ("search", SearchTool.input_schema()),
        ("git", GitTool.input_schema()),
        ("web", WebTool::new().input_schema()),
        ("todo", TodoTool.input_schema()),
    ];
    #[cfg(unix)]
    let tools = {
        let mut tools = tools;
        tools.push(("shell", ez_tools::ShellTool.input_schema()));
        tools
    };

    for (name, schema) in tools {
        assert_eq!(schema["type"], "object", "{name}: {schema}");
        assert!(schema.get("oneOf").is_none(), "{name}: {schema}");
        assert!(schema.get("anyOf").is_none(), "{name}: {schema}");
    }
}
