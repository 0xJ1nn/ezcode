//! Images: how each provider gets them, and what the catalog knows about them.

use std::sync::Arc;

use ez_models::anthropic::anthropic_body;
use ez_models::bedrock::bedrock_body;
use ez_models::gemini::gemini_body;
use ez_models::openai_responses::responses_body;
use ez_models::{Catalog, Limits, Message, Request, parse_models_dev_json};
use ez_protocol::{Effort, Image, ImageType, ModelId};
use serde_json::json;

#[test]
fn an_image_goes_to_each_provider_with_the_message_it_belongs_to() {
    let text = "what is this?";
    let messages = vec![
        Message::User { text: text.to_owned() },
        Message::Image(Arc::new(Image {
            media_type: ImageType::Png,
            data: "iVBO".to_owned(),
        })),
    ];
    let mut request = Request {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        model: ModelId {
            provider: "anthropic".to_owned(),
            id: "claude-sonnet-5-5".to_owned(),
        },
        messages,
        tools: Vec::new(),
        effort: Effort::Medium,
        limits: Limits::default(),
    };
    assert_eq!(
        anthropic_body(&request)["messages"],
        json!([{ "role": "user", "content": [
            { "type": "text", "text": text },
            {
                "type": "image",
                "source": { "type": "base64", "media_type": "image/png", "data": "iVBO" },
                "cache_control": { "type": "ephemeral" },
            },
        ] }])
    );
    request.model.id = "amazon.nova".to_owned();
    assert_eq!(
        bedrock_body(&request)["messages"],
        json!([{ "role": "user", "content": [
            { "text": text },
            { "image": { "format": "png", "source": { "bytes": "iVBO" } } },
        ] }])
    );
    assert_eq!(
        gemini_body(&request)["contents"],
        json!([{ "role": "user", "parts": [
            { "text": text },
            { "inlineData": { "mimeType": "image/png", "data": "iVBO" } },
        ] }])
    );
    assert_eq!(
        responses_body(&request)["input"],
        json!([{ "role": "user", "content": [
            { "type": "input_text", "text": text },
            { "type": "input_image", "image_url": "data:image/png;base64,iVBO" },
        ] }])
    );
}

#[test]
fn the_catalog_knows_what_a_provider_does_with_images() {
    let listed = r#"{"google":{"models":{
        "sees":{"modalities":{"input":["text","image"]}},
        "blind":{"modalities":{"input":["text"]}}
    }}}"#;
    let mut catalog = Catalog::builtin();
    catalog.list.merge(parse_models_dev_json(listed).unwrap_or_default());
    let limits = |provider: &str, id: &str| {
        catalog.limits(&ModelId {
            provider: provider.to_owned(),
            id: id.to_owned(),
        })
    };
    assert_eq!(limits("google", "sees").reads_images, Some(true));
    assert_eq!(limits("google", "sees").refused_images, [ImageType::Gif]);
    assert_eq!(limits("google", "blind").reads_images, Some(false));
    assert_eq!(
        limits("elsewhere", "blind").reads_images,
        None,
        "another provider's word"
    );
    assert_eq!(limits("bedrock", "new").reads_images, None);
    assert_eq!(limits("bedrock", "new").max_image, Some(5_000_000));
}
