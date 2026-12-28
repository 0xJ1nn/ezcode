//! Images in a message: `@` and the path of the file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ez_models::{Limits, Message, image_from_bytes};
use ez_protocol::{Image, ToolResult};

const KINDS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// Whether a path has the name of an image file.
pub fn is_image(path: &str) -> bool {
    let kind = Path::new(path).extension().and_then(|kind| kind.to_str());
    kind.is_some_and(|kind| KINDS.iter().any(|known| kind.eq_ignore_ascii_case(known)))
}

/// How a message names a file. A space in the path gets a backslash, as in a shell.
pub fn mention(path: &str) -> String {
    let mut out = "@".to_owned();
    for letter in path.chars() {
        if letter.is_whitespace() {
            out.push('\\');
        }
        out.push(letter);
    }
    out
}

/// Splits text where it has a space without a backslash, and takes the escaping backslashes out.
pub fn words(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter.is_whitespace() {
            words.push(String::new());
        } else if let Some(word) = words.last_mut() {
            if letter == '\\' {
                match letters.peek().copied() {
                    Some(next) if next.is_whitespace() || next == '\\' => {
                        word.push(next);
                        letters.next();
                    }
                    _ => word.push('\\'),
                }
            } else {
                word.push(letter);
            }
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

/// Reads the images a message names. A name without an image behind it stays a word of the message.
pub(crate) async fn attached(text: &str, cwd: &Path) -> Vec<Arc<Image>> {
    let mut images = Vec::new();
    for path in mentioned(text) {
        let bytes = tokio::fs::read(cwd.join(path)).await;
        images.extend(bytes.ok().and_then(|bytes| image_from_bytes(&bytes)).map(Arc::new));
    }
    images
}

fn mentioned(text: &str) -> Vec<PathBuf> {
    let words = words(text);
    // The end of a sentence is not part of a name.
    let end = ['.', ',', ';', ':', '!', '?', ')'];
    let paths = words
        .iter()
        .filter_map(|word| Some(word.strip_prefix('@')?.trim_end_matches(end)));
    paths.filter(|path| is_image(path)).map(PathBuf::from).collect()
}

/// The conversation as a model with these limits can take it: a note stands for an image it cannot.
pub(crate) fn readable(messages: &[Message], limits: &Limits) -> Vec<Message> {
    let fits = |image: &Arc<Image>| match refusal(image, limits) {
        Some(reason) => Message::User {
            text: format!("(The image was not sent to you: {reason}. Tell the user.)"),
        },
        None => Message::Image(Arc::clone(image)),
    };
    let mut out = Vec::with_capacity(messages.len());
    // Providers want the results of all calls first, and most take no pictures inside one.
    let mut shown = Vec::new();
    for message in messages {
        if !matches!(message, Message::Tool { .. }) {
            out.append(&mut shown);
        }
        match message {
            Message::Image(image) => out.push(fits(image)),
            Message::Tool {
                result: ToolResult::Pictures { images, .. },
                ..
            } => {
                out.push(message.clone());
                shown.extend(images.iter().map(fits));
            }
            Message::System { .. } | Message::User { .. } | Message::Model { .. } | Message::Tool { .. } => {
                out.push(message.clone());
            }
        }
    }
    out.append(&mut shown);
    out
}

fn refusal(image: &Image, limits: &Limits) -> Option<String> {
    if limits.reads_images == Some(false) {
        return Some("this model cannot read images".to_owned());
    }
    if limits.refused_images.contains(&image.media_type) {
        return Some(format!("this provider does not accept {}", image.media_type.name()));
    }
    let size = image.data.len() as u64;
    let most = limits.max_image.filter(|most| size > *most)?;
    Some(format!(
        "it is {} MB in base64 and this provider accepts {} MB",
        size.div_ceil(1_000_000),
        most / 1_000_000
    ))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use ez_models::{Limits, Message};
    use ez_protocol::{Image, ImageType, ToolResult};

    use super::{mention, mentioned, readable};

    #[test]
    fn a_path_with_spaces_is_found_again() {
        let path = "/shots/Screenshot 2026-12-23 at 2.40\u{202f}PM.png";
        let text = format!("why does {} look so? see @src/a.rs and me@b.png", mention(path));
        assert_eq!(mentioned(&text), [PathBuf::from(path)]);
        assert_eq!(
            mentioned("@a.PNG,\n@b.webp. @c.svg"),
            ["a.PNG", "b.webp"].map(PathBuf::from)
        );
    }

    #[test]
    fn pictures_of_tools_come_after_all_results() {
        let image = Arc::new(Image {
            media_type: ImageType::Png,
            data: "iVBORw==".to_owned(),
        });
        let tool = |call_id: &str, images: Vec<Arc<Image>>| Message::Tool {
            call_id: call_id.to_owned(),
            result: ToolResult::Pictures {
                text: "[image: image/png]".to_owned(),
                images,
            },
        };
        let user = Message::User {
            text: "go on".to_owned(),
        };
        let messages = [tool("a", vec![Arc::clone(&image)]), tool("b", Vec::new()), user.clone()];
        let sent = readable(&messages, &Limits::default());
        let [a, b, _] = &messages;
        assert_eq!(sent, [a.clone(), b.clone(), Message::Image(Arc::clone(&image)), user]);
        let last = readable(&messages[..1], &Limits::default());
        assert_eq!(last, [a.clone(), Message::Image(image)]);
    }

    #[test]
    fn a_note_stands_for_an_image_the_model_cannot_take() {
        let messages = [Message::Image(Arc::new(Image {
            media_type: ImageType::Gif,
            data: "x".repeat(3_000_000),
        }))];
        let sent = |limits: Limits| match readable(&messages, &limits).as_slice() {
            [Message::User { text }] => text.clone(),
            same => {
                assert_eq!(same, messages);
                String::new()
            }
        };
        let most = |max_image| Limits {
            max_image: Some(max_image),
            ..Limits::default()
        };
        assert_eq!(sent(Limits::default()), "");
        assert_eq!(sent(most(3_000_000)), "");
        assert!(sent(most(2_000_000)).contains("it is 3 MB in base64 and this provider accepts 2 MB"));
        let blind = Limits {
            reads_images: Some(false),
            ..Limits::default()
        };
        assert!(sent(blind).contains("this model cannot read images"));
        let picky = Limits {
            refused_images: &[ImageType::Gif],
            ..Limits::default()
        };
        assert!(sent(picky).contains("does not accept gif"));
    }
}
