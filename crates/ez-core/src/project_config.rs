//! What a project's own config file may decide.
//!
//! The file comes with the code, so whoever wrote the code wrote it. It may choose how ez looks and which
//! model it suggests, and ask for more care. It may not send the user's key somewhere, or allow a command.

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
        let user_mode = user.pointer("/permissions/mode");
        let loosens = permissions
            .get("mode")
            .is_some_and(|mode| mode != "ask" && Some(mode) != user_mode);
        if loosens {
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
