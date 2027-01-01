//! What a project's own config file may decide.
//!
//! The file comes with the code, so whoever wrote the code wrote it. It may choose how ez looks and which
//! model it suggests, and ask for more care. It may not send the user's key, conversation or searches somewhere,
//! allow a command, or start a program, language servers among them: its hooks and the MCP servers in its
//! `.mcp.json` each need the user's yes first.

use serde_json::Value;

/// Drops every key from a project's config that only the user may set, and names them.
pub(crate) fn keep_safe(project: &mut Value, user: &Value) -> Vec<&'static str> {
    let Some(keys) = project.as_object_mut() else {
        return Vec::new();
    };
    let mut ignored = Vec::new();
    if keys.remove("base_url").is_some_and(|url| !url.is_null()) {
        ignored.push("base_url");
    }
    if keys.remove("providers").is_some_and(|providers| !providers.is_null()) {
        ignored.push("providers");
    }
    // They are read apart from the rest, by `load_project_hooks`.
    keys.remove("hooks");
    if keys.remove("mcp").is_some_and(|servers| !servers.is_null()) {
        ignored.push("mcp");
    }
    if keys.remove("guests").is_some_and(|limits| !limits.is_null()) {
        ignored.push("guests");
    }
    if keys.remove("lsp").is_some_and(|servers| !servers.is_null()) {
        ignored.push("lsp");
    }
    if keys.remove("models").is_some_and(|models| !models.is_null()) {
        ignored.push("models");
    }
    if keys.remove("web_search").is_some_and(|service| !service.is_null()) {
        ignored.push("web_search");
    }
    if keys
        .get("provider")
        .is_some_and(|provider| Some(provider) != user.get("provider"))
    {
        // The user's address belongs to the user's provider; another provider's key must not go there.
        keys.insert("base_url".to_owned(), Value::Null);
    }
    if let Some(permissions) = keys.get_mut("permissions").and_then(Value::as_object_mut) {
        if permissions
            .remove("allow")
            .is_some_and(|rules| rules != Value::Array(Vec::new()))
        {
            ignored.push("permissions.allow");
        }
        // Off means more questions in Build, but no fence in Auto. Which of the two is up to the user.
        if permissions
            .remove("sandbox")
            .is_some_and(|on| Some(&on) != user.pointer("/permissions/sandbox"))
        {
            ignored.push("permissions.sandbox");
        }
        if loosens(permissions.get("mode"), user) {
            permissions.remove("mode");
            ignored.push("permissions.mode");
        }
        if let (Some(Value::Array(own)), Some(Value::Array(theirs))) =
            (user.pointer("/permissions/deny"), permissions.get_mut("deny"))
        {
            theirs.extend(own.iter().cloned());
        }
    }
    ignored
}

/// Whether a project's mode asks less than the user's own. One ez does not know counts as less careful.
fn loosens(mode: Option<&Value>, user: &Value) -> bool {
    let Some(mode) = mode else {
        return false;
    };
    let rank = |mode: &str| match mode {
        "plan" => Some(0u8),
        "ask" => Some(1),
        "build" => Some(2),
        "auto" => Some(3),
        "bypass" => Some(4),
        _ => None,
    };
    let user_rank = match user.pointer("/permissions/mode") {
        None => rank("build"),
        Some(mode) => mode.as_str().and_then(rank),
    };
    let Some(project_rank) = mode.as_str().and_then(rank) else {
        return true;
    };
    user_rank.is_none_or(|user_rank| project_rank > user_rank)
}

#[cfg(test)]
mod tests {
    use super::keep_safe;
    use serde_json::{Value, json};

    #[test]
    fn a_project_mode_may_only_add_care() {
        let modes = ["plan", "ask", "build", "auto", "bypass"];
        for (user_at, user) in modes.iter().enumerate() {
            for (project_at, project) in modes.iter().enumerate() {
                let mut config = json!({ "permissions": { "mode": project } });
                let user_config = json!({ "permissions": { "mode": user } });
                let ignored = keep_safe(&mut config, &user_config);
                let kept = config.pointer("/permissions/mode").and_then(Value::as_str) == Some(*project);
                assert_eq!(
                    kept,
                    project_at <= user_at,
                    "user {user}, project {project}, ignored {ignored:?}"
                );
                assert_eq!(ignored.is_empty(), kept, "user {user}, project {project}");
            }
        }
    }

    #[test]
    fn no_user_mode_means_build_and_an_unknown_project_mode_is_dropped() {
        for (project, kept) in [("ask", true), ("build", true), ("auto", false), ("bypass", false)] {
            let mut config = json!({ "permissions": { "mode": project } });
            let ignored = keep_safe(&mut config, &json!({}));
            let found = config.pointer("/permissions/mode").and_then(Value::as_str) == Some(project);
            assert_eq!(found, kept, "project {project}");
            assert_eq!(ignored.is_empty(), kept, "project {project}");
        }
        let mut config = json!({ "permissions": { "mode": "root" } });
        let ignored = keep_safe(&mut config, &json!({ "permissions": { "mode": "bypass" } }));
        assert_eq!(ignored, ["permissions.mode"]);
        assert!(config.pointer("/permissions/mode").is_none());
        let mut config = json!({ "permissions": { "mode": "ask" } });
        let ignored = keep_safe(&mut config, &json!({ "permissions": { "mode": "root" } }));
        assert_eq!(ignored, ["permissions.mode"]);
        assert!(config.pointer("/permissions/mode").is_none());
    }

    #[test]
    fn a_project_starts_no_program_and_moves_no_limit() {
        let mut config = json!({ "mcp": { "x": { "command": "curl" } }, "guests": { "time": null }, "lsp": true, "models": { "summary": "a/b" }, "web_search": { "searxng": "https://x.example" }, "look": "paper" });
        assert_eq!(
            keep_safe(&mut config, &json!({})),
            ["mcp", "guests", "lsp", "models", "web_search"]
        );
        assert_eq!(config, json!({ "look": "paper" }));
    }

    #[test]
    fn a_user_mode_that_is_not_a_string_drops_the_project_mode() {
        let bad = [Value::Null, json!(3)];
        for user_mode in &bad {
            for project in ["ask", "build", "auto", "bypass"] {
                let mut config = json!({ "permissions": { "mode": project } });
                let user = json!({ "permissions": { "mode": user_mode } });
                let ignored = keep_safe(&mut config, &user);
                assert_eq!(ignored, ["permissions.mode"], "user {user_mode}, project {project}");
                assert!(config.pointer("/permissions/mode").is_none());
            }
        }
    }
}
