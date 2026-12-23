//! Reads image files into what providers take.

use ez_protocol::{Image, ImageType};

/// Reads the bytes of a file. `None` when they are not an image a message can contain.
pub fn image_from_bytes(bytes: &[u8]) -> Option<Image> {
    let media_type = match bytes {
        [0x89, b'P', b'N', b'G', ..] => ImageType::Png,
        [0xFF, 0xD8, 0xFF, ..] => ImageType::Jpeg,
        [b'G', b'I', b'F', b'8', ..] => ImageType::Gif,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ImageType::Webp,
        _ => return None,
    };
    let data = base64(bytes);
    Some(Image { media_type, data })
}

/// The whole image as an address, which is how the OpenAI formats take it.
pub(crate) fn data_url(image: &Image) -> String {
    format!("data:image/{};base64,{}", image.media_type.name(), image.data)
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().fold(0, |bits, byte| bits << 8 | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for place in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * place) & 63) as usize];
            out.push(if place > chunk.len() { '=' } else { char::from(letter) });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use ez_protocol::ImageType;

    use super::{base64, image_from_bytes};

    #[test]
    fn bytes_become_base64() {
        for (text, wanted) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(text.as_bytes()), wanted);
        }
        assert_eq!(base64(&[0xFF, 0xEF, 0xBE]), "/+++");
    }

    #[test]
    fn a_format_is_told_by_its_bytes_and_not_by_its_name() {
        let kind = |bytes: &[u8]| image_from_bytes(bytes).map(|image| image.media_type);
        assert_eq!(kind(b"\x89PNG\r\n"), Some(ImageType::Png));
        assert_eq!(kind(b"\xFF\xD8\xFF\xE0"), Some(ImageType::Jpeg));
        assert_eq!(kind(b"GIF89a"), Some(ImageType::Gif));
        assert_eq!(kind(b"RIFF\0\0\0\0WEBPVP8 "), Some(ImageType::Webp));
        assert_eq!(kind(b"<svg/>"), None);
        assert_eq!(kind(b""), None);
    }
}
