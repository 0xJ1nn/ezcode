//! A reply goes back to the model that wrote it as it came, and to another one as text and calls.

use ez_models::anthropic::anthropic_body;
use ez_models::bedrock::bedrock_body;
use ez_models::gemini::gemini_body;
use ez_models::openai_responses::responses_body;
use ez_models::{KeptReply, Message, Request, ToolCall};
use ez_protocol::{ModelId, ToolResult};
use serde_json::{Value, json};

fn model(id: &str) -> ModelId {
    ModelId {
        provider: "p".to_owned(),
        id: id.to_owned(),
    }
}

/// Two calls made together by the model `one`, both answered, and a note after them.
fn request(to: &str, kept: Value) -> Request {
    let call = |id: &str| ToolCall {
        call_id: id.to_owned(),
        name: "read".to_owned(),
        input: json!({ "path": id }),
    };
    let answer = |id: &str| Message::Tool {
        call_id: id.to_owned(),
        result: ToolResult::Ok { output: json!("ok") },
    };
    Request {
        session_id: "s".to_owned(),
        message_id: "m-3".to_owned(),
        model: model(to),
        messages: vec![
            Message::User { text: "go".to_owned() },
            Message::Model {
                text: "Reading.".to_owned(),
                calls: vec![call("a"), call("b")],
                kept: Some(KeptReply {
                    model: model("one"),
                    reply: kept,
                }),
            },
            answer("a"),
            answer("b"),
        ],
        tools: Vec::new(),
        effort: ez_protocol::Effort::Medium,
        limits: ez_models::Limits::default(),
    }
}

#[test]
fn claude_gets_its_signed_thinking_and_all_results_in_one_turn() {
    let kept = json!([{ "type": "thinking", "thinking": "hm", "signature": "s" }, { "type": "tool_use", "id": "a" }]);
    let body = anthropic_body(&request("one", kept.clone()));
    assert_eq!(body["messages"][1]["content"], kept);
    assert_eq!(body["messages"][2]["content"].as_array().map(Vec::len), Some(2));
    assert_eq!(body["messages"].as_array().map(Vec::len), Some(3));
    let other = anthropic_body(&request("two", kept));
    assert_eq!(other["messages"][1]["content"][0]["text"], "Reading.");
}

#[test]
fn gemini_gets_its_signature_the_name_of_the_tool_and_one_turn_of_answers() {
    let kept = json!([{ "functionCall": { "name": "read", "id": "a" }, "thoughtSignature": "s" }]);
    let body = gemini_body(&request("one", kept.clone()));
    assert_eq!(body["contents"][1]["parts"], kept);
    let answers = &body["contents"][2]["parts"];
    assert_eq!(answers[0]["functionResponse"]["name"], "read");
    assert_eq!(answers[0]["functionResponse"]["id"], "a");
    assert!(answers[1]["functionResponse"].get("id").is_none());
    let other = gemini_body(&request("two", kept));
    assert!(other["contents"][1]["parts"][1]["thoughtSignature"].is_string());
    assert!(other["contents"][1]["parts"][2].get("thoughtSignature").is_none());
}

#[test]
fn the_responses_api_gets_its_reasoning_and_keeps_nothing() {
    let kept = json!([{ "type": "reasoning", "encrypted_content": "x" }, { "type": "function_call", "call_id": "a" }]);
    let body = responses_body(&request("one", kept.clone()));
    assert_eq!(body["store"], false);
    assert_eq!(body["input"][1], kept[0]);
    assert_eq!(body["input"][2], kept[1]);
    let other = responses_body(&request("two", kept));
    assert_eq!(other["input"][1]["content"], "Reading.");
}

#[test]
fn bedrock_gets_one_turn_per_speaker() {
    let kept = json!([{ "reasoningContent": { "reasoningText": { "text": "hm", "signature": "s" } } }]);
    let body = bedrock_body(&request("one", kept.clone()));
    assert_eq!(body["messages"][1]["content"], kept);
    let turns = body["messages"].as_array().map(Vec::len);
    assert_eq!(turns, Some(3));
    assert_eq!(body["messages"][2]["content"].as_array().map(Vec::len), Some(2));
}
