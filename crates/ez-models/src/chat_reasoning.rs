//! The model's reasoning in the Chat Completions format, which some providers want back with the reply.

use serde_json::{Map, Value, json};

/// Where DeepSeek, Moonshot and Zhipu put the reasoning, and expect it back.
const TEXT: &str = "reasoning_content";
/// Where OpenRouter puts it, signatures included.
const DETAILS: &str = "reasoning_details";

/// The reasoning of one reply, gathered from its pieces.
#[derive(Debug, Default)]
pub(crate) struct ChatReasoning {
    text: String,
    details: Vec<Value>,
    /// The reasoning and the text of a reply that comes as typed pieces, the way Mistral sends it.
    pieces: [String; 2],
}

impl ChatReasoning {
    /// Reads the reasoning out of one piece of the reply.
    pub(crate) fn read(&mut self, delta: &Value) {
        let content = &delta["content"];
        self.pieces[1].push_str(content.as_str().unwrap_or_default());
        for piece in content.as_array().into_iter().flatten() {
            let text = |path: &str| piece.pointer(path).and_then(Value::as_str).unwrap_or_default();
            self.pieces[0].push_str(text("/thinking/0/text"));
            self.pieces[1].push_str(text("/text"));
        }
        self.text
            .push_str(delta.get(TEXT).and_then(Value::as_str).unwrap_or_default());
        for piece in delta.get(DETAILS).and_then(Value::as_array).into_iter().flatten() {
            self.detail(piece);
        }
    }

    /// Joins a piece to the block it goes on with: the same place and kind.
    fn detail(&mut self, piece: &Value) {
        let same = |block: &&mut Value| block["index"] == piece["index"] && block["type"] == piece["type"];
        let Some(block) = self.details.iter_mut().find(same).and_then(Value::as_object_mut) else {
            self.details.push(piece.clone());
            return;
        };
        for (key, value) in piece.as_object().into_iter().flatten() {
            match (block.get_mut(key), value) {
                (Some(Value::String(text)), Value::String(more))
                    if matches!(key.as_str(), "text" | "summary" | "data") =>
                {
                    text.push_str(more);
                }
                (_, Value::Null) => {}
                _ => {
                    block.insert(key.clone(), value.clone());
                }
            }
        }
    }

    /// The fields to send back with the reply, if there are any.
    pub(crate) fn kept(self) -> Option<Value> {
        let mut fields = Map::new();
        if !self.text.is_empty() {
            fields.insert(TEXT.to_owned(), Value::String(self.text));
        }
        if !self.details.is_empty() {
            fields.insert(DETAILS.to_owned(), Value::Array(self.details));
        }
        let [thinking, text] = self.pieces;
        if !thinking.is_empty() {
            let mut content = vec![json!({ "type": "thinking", "thinking": [{ "type": "text", "text": thinking }] })];
            if !text.is_empty() {
                content.push(json!({ "type": "text", "text": text }));
            }
            fields.insert("content".to_owned(), Value::Array(content));
        }
        (!fields.is_empty()).then_some(Value::Object(fields))
    }
}

/// Puts the kept reasoning into the message that goes back. `model` is the one it goes to.
pub(crate) fn give_back(message: &mut Value, kept: Option<&Value>, model: &str) {
    for (key, value) in kept.and_then(Value::as_object).into_iter().flatten() {
        message[key] = value.clone();
    }
    // DeepSeek refuses a conversation with tools in which a reply has none.
    if model.to_ascii_lowercase().contains("deepseek") && message.get(TEXT).is_none() {
        message[TEXT] = json!("");
    }
}

#[cfg(test)]
mod tests {
    use super::{ChatReasoning, give_back};
    use serde_json::json;

    #[test]
    fn pieces_of_one_block_join_and_go_back() {
        let mut reasoning = ChatReasoning::default();
        for delta in [
            json!({ "reasoning_content": "a", "reasoning_details": [{ "type": "reasoning.text", "index": 0, "text": "a" }] }),
            json!({ "reasoning_content": "b", "reasoning_details": [{ "type": "reasoning.text", "index": 0, "text": "b", "signature": null }] }),
            json!({ "reasoning_details": [{ "type": "reasoning.text", "index": 0, "signature": "s" }] }),
            json!({ "content": "hi" }),
        ] {
            reasoning.read(&delta);
        }
        let kept = reasoning.kept();
        let mut message = json!({ "role": "assistant", "content": "hi" });
        give_back(&mut message, kept.as_ref(), "x");
        assert_eq!(message["reasoning_content"], "ab");
        assert_eq!(
            message["reasoning_details"],
            json!([{ "type": "reasoning.text", "index": 0, "text": "ab", "signature": "s" }])
        );
    }

    #[test]
    fn typed_pieces_go_back_as_the_content() {
        let mut reasoning = ChatReasoning::default();
        for delta in [
            json!({ "content": [{ "type": "thinking", "thinking": [{ "type": "text", "text": "hm" }] }] }),
            json!({ "content": [{ "type": "thinking", "thinking": [{ "type": "text", "text": "m" }] }] }),
            json!({ "content": "yes" }),
        ] {
            reasoning.read(&delta);
        }
        let mut message = json!({ "role": "assistant", "content": "yes" });
        give_back(&mut message, reasoning.kept().as_ref(), "mistral-large-latest");
        let whole = json!([
            { "type": "thinking", "thinking": [{ "type": "text", "text": "hmm" }] },
            { "type": "text", "text": "yes" },
        ]);
        assert_eq!(message["content"], whole);
    }

    #[test]
    fn deepseek_gets_the_field_even_when_another_model_wrote_the_reply() {
        let mut message = json!({ "role": "assistant" });
        give_back(&mut message, None, "deepseek-v4-pro");
        assert_eq!(message["reasoning_content"], "");
        let mut other = json!({ "role": "assistant" });
        give_back(&mut other, None, "gpt-5.6");
        assert!(other.get("reasoning_content").is_none());
    }
}
