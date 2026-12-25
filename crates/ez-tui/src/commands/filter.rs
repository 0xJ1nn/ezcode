//! Looking up and filtering commands for the slash list, palette and help search.

use crate::commands::{COMMANDS, CommandSpec};

/// Finds the command with slash name `name`, including its leading slash.
pub fn find_slash(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|cmd| !cmd.slash.is_empty() && cmd.slash == name)
}

/// Returns registered commands with a slash name matching `query`.
/// Start of the name comes first; otherwise the query may appear in the name or description.
pub fn slash_matches(query: &str) -> Vec<&'static CommandSpec> {
    let needle = query.to_ascii_lowercase();
    let named: Vec<&'static CommandSpec> = COMMANDS.iter().filter(|cmd| !cmd.slash.is_empty()).collect();
    let prefix: Vec<&'static CommandSpec> = named
        .iter()
        .copied()
        .filter(|cmd| cmd.slash[1..].to_ascii_lowercase().starts_with(&needle))
        .collect();
    if !prefix.is_empty() {
        return prefix;
    }
    named
        .into_iter()
        .filter(|cmd| {
            cmd.slash[1..].to_ascii_lowercase().contains(&needle)
                || cmd.description.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}

/// Filters registered commands by case-insensitive substring match against label, description, group or key.
pub fn filter_commands(query: &str) -> Vec<&'static CommandSpec> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return COMMANDS.iter().collect();
    }
    COMMANDS
        .iter()
        .filter(|cmd| {
            cmd.label.to_ascii_lowercase().contains(&needle)
                || cmd.description.to_ascii_lowercase().contains(&needle)
                || cmd.group.title().contains(&needle)
                || cmd.key.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}
