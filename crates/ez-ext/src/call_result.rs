//! What the answer of an MCP server says and shows.

use std::sync::Arc;

use ez_protocol::{Image, ImageType};
use rmcp::model::{CallToolResult, ContentBlock, ResourceContents};

/// How the base64 of each format begins. A server can name a wrong one, and a provider refuses the whole
/// conversation for it.
const FORMATS: [(&str, ImageType); 4] = [
    ("iVBORw0KGgo", ImageType::Png),
    ("/9j/", ImageType::Jpeg),
    ("R0lGOD", ImageType::Gif),
    ("UklGR", ImageType::Webp),
];

/// The pictures of an answer that a model can be shown.
pub(crate) fn pictures(result: &CallToolResult) -> Vec<Arc<Image>> {
    let images = result.content.iter().filter_map(|block| match block {
        ContentBlock::Image(image) => Some(image.data.as_str()),
        _ => None,
    });
    images.filter_map(picture).map(Arc::new).collect()
}

fn picture(data: &str) -> Option<Image> {
    let (_, media_type) = FORMATS.into_iter().find(|(beginning, _)| data.starts_with(beginning))?;
    let letters = data.trim_end_matches('=');
    let is_base64 = data.len().is_multiple_of(4)
        && data.len() - letters.len() <= 2
        && letters
            .bytes()
            .all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, b'+' | b'/'));
    is_base64.then(|| Image {
        media_type,
        data: data.to_owned(),
    })
}

/// The words of an answer, with a line for each part that has none.
pub(crate) fn words(result: &CallToolResult) -> String {
    let mut parts = Vec::with_capacity(result.content.len());
    for block in &result.content {
        match block {
            ContentBlock::Text(text) => parts.push(text.text.clone()),
            ContentBlock::Image(image) => parts.push(format!("[image: {}]", image.mime_type)),
            ContentBlock::Audio(audio) => parts.push(format!("[audio: {}]", audio.mime_type)),
            ContentBlock::ResourceLink(link) => {
                if link.name.is_empty() {
                    parts.push(format!("[resource link: {}]", link.uri));
                } else {
                    parts.push(format!("[resource link: {} ({})]", link.name, link.uri));
                }
            }
            ContentBlock::Resource(embedded) => match &embedded.resource {
                ResourceContents::TextResourceContents { text, .. } => parts.push(text.clone()),
                ResourceContents::BlobResourceContents { uri, mime_type, .. } => match mime_type {
                    Some(mime) => parts.push(format!("[resource: {uri} ({mime})]")),
                    None => parts.push(format!("[resource: {uri}]")),
                },
                _ => parts.push("[resource]".to_owned()),
            },
            _ => parts.push("[unsupported content]".to_owned()),
        }
    }
    let joined = parts.join("\n");
    if !joined.is_empty() {
        return joined;
    }
    match &result.structured_content {
        Some(value) => serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string()),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use rmcp::model::{CallToolResult, ContentBlock, Resource};
    use serde_json::json;

    use super::{pictures, words};

    #[test]
    fn only_pictures_a_provider_can_read_are_shown() {
        let shown = |data: &str, kind: &str| {
            let result = CallToolResult::success(vec![ContentBlock::image(data, kind)]);
            pictures(&result).first().map(|image| image.media_type.name())
        };
        assert_eq!(shown("iVBORw0KGgo=", "image/png"), Some("png"));
        assert_eq!(shown("/9j/4AAQSkZJ", "image/png"), Some("jpeg"));
        for broken in ["", "abc", "iVBORw0KGgo", "iVBORw0KGgo\n", "iVBORw0KGg o=", "PHN2Zz48"] {
            assert_eq!(shown(broken, "image/png"), None, "{broken:?}");
        }
    }

    #[test]
    fn formats_content_blocks_and_structured_fallback() {
        let result = CallToolResult::success(vec![
            ContentBlock::text("first"),
            ContentBlock::image("abc", "image/png"),
            ContentBlock::audio("def", "audio/wav"),
            ContentBlock::resource_link(Resource::new("file:///a.txt", "a.txt")),
            ContentBlock::text("last"),
        ]);
        assert_eq!(
            words(&result),
            "first\n[image: image/png]\n[audio: audio/wav]\n[resource link: a.txt (file:///a.txt)]\nlast"
        );
        let mut structured = CallToolResult::default();
        structured.structured_content = Some(json!({ "ok": true }));
        assert!(words(&structured).contains("\"ok\": true"));
    }
}
