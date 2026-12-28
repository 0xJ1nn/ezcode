//! The work of a session: a turn, one more try, or summing up. It begins once the provider's key is there.

use std::sync::Arc;
use std::time::Duration;

use crate::error::ConnectError;
use ez_core::{CompactEnd, Session};
use ez_protocol::{Environment, UiUpdate};
use ez_skills::Skill;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::hooks::SessionHooks;
use crate::host::WindowId;
use crate::host::catalog::{SharedCatalog, lock};
use crate::host::live::Live;
use crate::mcp::McpServers;
use crate::provider_key::find_key_with;
use crate::providers::{Configured, Connected, connect};
use crate::tools_adapter::BuiltinTools;

/// How long the keychain or an MCP server may take before the user is told that a turn waits for it.
const QUIET_WAIT: Duration = Duration::from_secs(2);

/// What keeps a session busy.
pub(super) enum Work {
    Prompt { text: String, from: Option<WindowId> },
    Again { from: Option<WindowId> },
    Compact { from: Option<WindowId> },
}

/// What a session works with.
pub(super) struct Means<'a> {
    pub(super) configured: &'a Configured,
    pub(super) catalog: &'a SharedCatalog,
    pub(super) tools: &'a BuiltinTools,
    pub(super) mcp: &'a McpServers,
    pub(super) hooks: &'a SessionHooks,
    pub(super) env: &'a Environment,
    pub(super) live: &'a Arc<Live>,
}

/// Finds the provider's key, and tells the user what a longer wait is for.
async fn key(provider: &str, means: &Means<'_>) -> Option<String> {
    let listed = lock(means.catalog)
        .list
        .provider(provider)
        .and_then(|entry| entry.key_env.clone());
    let mut finding = Box::pin(find_key_with(provider, means.configured, listed.as_deref(), means.env));
    if let Ok(key) = tokio::time::timeout(QUIET_WAIT, &mut finding).await {
        return key;
    }
    means.live.send(&UiUpdate::Toast {
        text: "waiting for the OS keychain".to_owned(),
        sub: Some("it may be asking for its password".to_owned()),
        error: false,
    });
    finding.await
}

/// The tools of this turn, with those of the MCP servers that are there. What the user has to know of the others
/// goes into the conversation.
async fn all_tools(id: &str, means: &Means<'_>) -> BuiltinTools {
    let mut starting = Box::pin(means.mcp.get_ready());
    let lines = match tokio::time::timeout(QUIET_WAIT, &mut starting).await {
        Ok(lines) => lines,
        Err(_) => {
            means.live.send(&UiUpdate::Toast {
                text: "waiting for MCP servers".to_owned(),
                sub: Some("ez mcp lists them".to_owned()),
                error: false,
            });
            starting.await
        }
    };
    for line in lines {
        means.live.send(&UiUpdate::Notice(id.to_owned(), line));
    }
    means.tools.clone().with_outside(means.mcp.tools())
}

/// Connects the provider, then does the work. Hands the work back when it could not begin, with the reason
/// unless the user stopped it.
pub(super) async fn begin(
    session: &mut Session,
    work: Work,
    means: &Means<'_>,
    cancel: CancellationToken,
) -> Result<Option<String>, (Work, Option<ConnectError>)> {
    let key = tokio::select! {
        key = key(&session.model.provider, means) => key,
        () = cancel.cancelled() => return Err((work, None)),
    };
    let connected = connect(&session.model, means.configured, &lock(means.catalog), means.env, key);
    match connected {
        Ok(provider) => {
            let tools = tokio::select! {
                tools = all_tools(&session.id, means) => tools,
                () = cancel.cancelled() => return Err((work, None)),
            };
            let (id, live) = (session.id.clone(), Arc::clone(means.live));
            let tell = move |line: String| live.send(&UiUpdate::Notice(id.clone(), line));
            session.set_hooks(means.hooks.ready(tell).await);
            let result = do_work(session, work, &provider, &tools, means.live, cancel).await;
            crate::tui_session::record_turn_usage(session);
            Ok(result)
        }
        Err(why) => Err((work, Some(why))),
    }
}

/// Does the work, and returns what the user should know about it that no event says.
async fn do_work(
    session: &mut Session,
    work: Work,
    provider: &Connected,
    tools: &BuiltinTools,
    live: &Live,
    cancel: CancellationToken,
) -> Option<String> {
    match work {
        Work::Prompt { text, .. } => {
            match named_skill(&text, tools.skills()) {
                Some(input) => {
                    session
                        .call_for_user(&text, "skill", input, tools, cancel.clone())
                        .await;
                    session.continue_turn(provider, tools, live, cancel).await;
                }
                None => {
                    session.run_turn(&text, provider, tools, live, cancel).await;
                }
            }
            None
        }
        Work::Again { .. } => {
            session.continue_turn(provider, tools, live, cancel).await;
            None
        }
        Work::Compact { .. } => match session.compact(provider, tools, cancel).await {
            CompactEnd::Done => None,
            CompactEnd::Nothing => Some("there is nothing to sum up yet".to_owned()),
            CompactEnd::Stopped => Some("stopped; the conversation is as it was".to_owned()),
            CompactEnd::Failed(message) => Some(format!("could not sum up: {message}")),
        },
    }
}

/// The call a message such as `/release 1.2` stands for, when there is a skill of that name.
fn named_skill(text: &str, skills: &[Skill]) -> Option<Value> {
    let rest = text.strip_prefix('/')?;
    let (name, arguments) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let skill = skills.iter().find(|skill| skill.name == name)?;
    Some(json!({ "name": skill.name, "arguments": arguments.trim() }))
}

#[cfg(test)]
mod tests {
    use super::named_skill;
    use ez_skills::Skill;
    use serde_json::json;

    #[test]
    fn a_message_that_starts_with_a_skill_opens_it() {
        let skills = [Skill {
            name: "release".to_owned(),
            description: "Ship.".to_owned(),
            folder: "/s/release".into(),
            user_only: false,
        }];
        let opened = Some(json!({ "name": "release", "arguments": "1.2 now" }));
        assert_eq!(named_skill("/release 1.2 now", &skills), opened);
        let bare = Some(json!({ "name": "release", "arguments": "" }));
        assert_eq!(named_skill("/release", &skills), bare);
        for text in ["release", "/releases", "/usr/bin/release", "see /release"] {
            assert_eq!(named_skill(text, &skills), None, "{text}");
        }
    }
}
