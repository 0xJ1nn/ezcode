//! What a message of the user starts: a turn, or a skill or command by its name.

use ez_core::{ApprovalGate, Session, TurnEnd};
use ez_skills::Skill;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::providers::Connected;
use crate::tools_adapter::BuiltinTools;

/// Runs the turn `text` starts. A text such as `/release 1.2` opens the skill or command of that name first.
pub async fn run_prompt<G: ApprovalGate>(
    session: &mut Session,
    text: &str,
    provider: &Connected,
    tools: &BuiltinTools,
    gate: &G,
    cancel: CancellationToken,
) -> TurnEnd {
    let Some(input) = named_skill(text, tools.skills()) else {
        return session.run_turn(text, provider, tools, gate, cancel).await;
    };
    session.call_for_user(text, "skill", input, tools, cancel.clone()).await;
    session.continue_turn(provider, tools, gate, cancel).await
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
            command: None,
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
