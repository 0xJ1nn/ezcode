//! What a hook answers: by its exit code, or with JSON on its output.

use ez_core::Word;
use ez_tools::Ended;
use serde::Deserialize;
use serde_json::Value;

use super::event::About;

/// The exit code that says no.
const NO: i32 = 2;

/// What one hook said, and what the user should read of it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Answered {
    pub(super) word: Word,
    pub(super) lines: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Reply {
    #[serde(rename = "continue")]
    goes_on: Option<bool>,
    stop_reason: Option<String>,
    system_message: Option<String>,
    decision: Option<String>,
    reason: Option<String>,
    hook_specific_output: Specific,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Specific {
    permission_decision: Option<String>,
    permission_decision_reason: Option<String>,
    additional_context: Option<String>,
    updated_input: Option<Value>,
    updated_tool_output: Option<Value>,
}

/// Reads an answer. `Err` says what is wrong with it, to follow the hook's name.
pub(super) fn understand(about: About, said: &[u8], ended: &Ended) -> Result<Answered, String> {
    let errors = ended.errors.trim();
    match ended.code {
        Some(0) => {}
        Some(NO) => return Ok(said_no(about, errors)),
        Some(code) => {
            let first = errors
                .lines()
                .next()
                .map(|line| format!(": {line}"))
                .unwrap_or_default();
            return Err(format!("failed with exit code {code}{first}"));
        }
        None => return Err("was ended by a signal".to_owned()),
    }
    let said = String::from_utf8_lossy(said);
    let said = said.trim();
    if said.starts_with('{') {
        let reply = serde_json::from_str(said).map_err(|error| format!("answered with broken JSON: {error}"))?;
        return read(about, reply);
    }
    let mut answered = Answered::default();
    if about == About::SessionStart && !said.is_empty() {
        answered.word.add.push(said.to_owned());
    }
    Ok(answered)
}

fn said_no(about: About, errors: &str) -> Answered {
    let mut answered = Answered::default();
    let why = if errors.is_empty() { "a hook said no" } else { errors }.to_owned();
    match about {
        About::BeforeTool | About::Stop | About::AfterTool => answered.word.stop = Some(why),
        About::SessionStart => answered.lines.push(why),
    }
    answered
}

fn read(about: About, reply: Reply) -> Result<Answered, String> {
    let specific = reply.hook_specific_output;
    if specific.updated_input.is_some() {
        return Err("wants to change the call with `updatedInput`, which hooks cannot do here".to_owned());
    }
    if specific.updated_tool_output.is_some() {
        return Err("wants to change the result with `updatedToolOutput`, which hooks cannot do here".to_owned());
    }
    let mut answered = Answered::default();
    answered.lines.extend(reply.system_message);
    answered.word.add.extend(specific.additional_context);
    if reply.goes_on == Some(false) {
        answered.word.end = true;
        answered.lines.extend(reply.stop_reason);
    }
    if reply.decision.as_deref() == Some("block") && about != About::SessionStart {
        answered.word.stop = Some(reply.reason.clone().unwrap_or_else(|| "a hook said no".to_owned()));
    }
    if about != About::BeforeTool {
        return Ok(answered);
    }
    let why = specific.permission_decision_reason.or(reply.reason);
    match specific.permission_decision.as_deref() {
        // The rules and the mode decide what runs without a question. A hook cannot.
        None | Some("allow" | "defer") => {}
        Some("deny") => answered.word.stop = Some(why.unwrap_or_else(|| "a hook said no".to_owned())),
        Some("ask") => answered.word.ask = Some(why.unwrap_or_else(|| "it wants you to decide".to_owned())),
        Some(other) => return Err(format!("answered with the permission `{other}`, which there is not")),
    }
    if answered.word.end && answered.word.stop.is_none() {
        answered.word.stop = Some("a hook ended the turn".to_owned());
    }
    Ok(answered)
}

#[cfg(test)]
mod tests {
    use ez_core::Word;
    use ez_tools::Ended;

    use super::{About, Answered, understand};

    fn word(about: About, said: &str, code: i32, errors: &str) -> Result<Answered, String> {
        let ended = Ended {
            code: Some(code),
            errors: errors.to_owned(),
        };
        understand(about, said.as_bytes(), &ended)
    }

    fn stop(why: &str) -> Word {
        Word {
            stop: Some(why.to_owned()),
            ..Word::default()
        }
    }

    #[test]
    fn exit_codes_say_yes_no_or_broken() {
        assert_eq!(word(About::BeforeTool, "", 0, "noise"), Ok(Answered::default()));
        let no = word(About::BeforeTool, "", 2, "not on Fridays\n").map(|said| said.word);
        assert_eq!(no, Ok(stop("not on Fridays")));
        let broken = word(About::BeforeTool, "", 127, "sh: x: not found\nmore");
        assert_eq!(broken, Err("failed with exit code 127: sh: x: not found".to_owned()));
        let start = word(About::SessionStart, "", 2, "no network");
        assert_eq!(start.map(|said| said.lines), Ok(vec!["no network".to_owned()]));
    }

    #[test]
    fn words_on_the_output_count_only_when_a_session_starts() {
        let heard = |about| word(about, "The build is red.\n", 0, "").map(|said| said.word.add);
        assert_eq!(heard(About::SessionStart), Ok(vec!["The build is red.".to_owned()]));
        assert_eq!(heard(About::AfterTool), Ok(Vec::new()));
        assert_eq!(heard(About::Stop), Ok(Vec::new()));
    }

    #[test]
    fn a_permission_only_becomes_stricter() {
        let permission = |decision: &str| {
            let said = format!(
                r#"{{"hookSpecificOutput":{{"hookEventName":"PreToolUse","permissionDecision":"{decision}","permissionDecisionReason":"why"}}}}"#
            );
            word(About::BeforeTool, &said, 0, "").map(|said| said.word)
        };
        assert_eq!(permission("allow"), Ok(Word::default()));
        assert_eq!(permission("deny"), Ok(stop("why")));
        assert_eq!(permission("ask").map(|word| word.ask), Ok(Some("why".to_owned())));
        assert!(permission("perhaps").is_err());
    }

    #[test]
    fn json_can_add_block_and_end() {
        let added = word(
            About::AfterTool,
            r#"{"systemMessage":"seen","hookSpecificOutput":{"additionalContext":"run the tests"}}"#,
            0,
            "",
        );
        let expected = Answered {
            word: Word {
                add: vec!["run the tests".to_owned()],
                ..Word::default()
            },
            lines: vec!["seen".to_owned()],
        };
        assert_eq!(added, Ok(expected));
        let blocked = word(About::Stop, r#"{"decision":"block","reason":"tests fail"}"#, 0, "");
        assert_eq!(blocked.map(|said| said.word), Ok(stop("tests fail")));
        let ended = word(About::BeforeTool, r#"{"continue":false,"stopReason":"enough"}"#, 0, "");
        assert!(ended.is_ok_and(|said| said.word.end && said.word.stop.is_some() && said.lines == ["enough"]));
    }

    #[test]
    fn what_cannot_be_done_is_said() {
        for said in [
            "{ not json",
            r#"{"hookSpecificOutput":{"updatedInput":{"command":"ls"}}}"#,
            r#"{"hookSpecificOutput":{"updatedToolOutput":"x"}}"#,
        ] {
            assert!(word(About::BeforeTool, said, 0, "").is_err(), "{said}");
        }
    }
}
