//! Converts file paths to and from `file://` URIs.

use std::path::{Path, PathBuf};

/// How Windows begins the full path of a file that is there.
#[cfg(any(not(unix), test))]
const LONG: &str = r"\\?\";

/// Encodes a local filesystem path as a `file://` URI.
pub(crate) fn path_to_uri(path: &Path) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        encode_unix_bytes(path.as_os_str().as_bytes())
    }
    #[cfg(not(unix))]
    {
        encode_file_uri_str(&path.to_string_lossy(), cfg!(windows))
    }
}

/// Decodes a `file://` URI into a local filesystem path, or `None` if it is not a local file URI.
pub(crate) fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let bytes = decode_file_uri_bytes(uri)?;
    #[cfg(unix)]
    {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(OsString::from_vec(bytes)))
    }
    #[cfg(not(unix))]
    {
        let text = String::from_utf8(bytes).ok()?;
        Some(PathBuf::from(windows_path(&text)))
    }
}

/// Returns `path` relative to `folder` using `/` separators, or `None` if outside `folder`.
pub(crate) fn relative_path(folder: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(folder).ok()?;
    let mut parts = Vec::new();
    for component in rel.components() {
        parts.push(component.as_os_str().to_string_lossy().into_owned());
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

#[cfg(any(not(unix), test))]
fn encode_file_uri_str(path: &str, windows: bool) -> String {
    if !windows {
        return encode_unix_bytes(path.as_bytes());
    }
    let slashed = path.strip_prefix(LONG).unwrap_or(path).replace('\\', "/");
    let trimmed = slashed.strip_prefix('/').unwrap_or(&slashed);
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let mut out = String::from("file:///");
        out.push(char::from(bytes[0].to_ascii_uppercase()));
        out.push(':');
        push_encoded_bytes(&mut out, &bytes[2..]);
        return out;
    }
    encode_unix_bytes(slashed.as_bytes())
}

fn encode_unix_bytes(bytes: &[u8]) -> String {
    let mut out = String::from("file://");
    push_encoded_bytes(&mut out, bytes);
    out
}

fn push_encoded_bytes(out: &mut String, bytes: &[u8]) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &byte in bytes {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
}

fn decode_file_uri_bytes(uri: &str) -> Option<Vec<u8>> {
    let prefix = uri.get(..7)?;
    if !prefix.eq_ignore_ascii_case("file://") {
        return None;
    }
    let rest = &uri[7..];
    let path_part = if rest.starts_with('/') {
        rest
    } else if rest
        .get(..10)
        .is_some_and(|head| head.eq_ignore_ascii_case("localhost/"))
    {
        &rest[9..]
    } else {
        return None;
    };
    percent_decode(path_part.as_bytes())
}

fn percent_decode(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%' {
            let hi = hex_value(*bytes.get(idx + 1)?)?;
            let lo = hex_value(*bytes.get(idx + 2)?)?;
            out.push((hi << 4) | lo);
            idx += 3;
        } else {
            out.push(bytes[idx]);
            idx += 1;
        }
    }
    Some(out)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// The path the way Windows gives it for a file that is there, so that it equals the path of the change.
#[cfg(any(not(unix), test))]
fn windows_path(decoded: &str) -> String {
    let path = decoded.strip_prefix('/').unwrap_or(decoded);
    match path.as_bytes() {
        [drive, b':', b'/', ..] if drive.is_ascii_alphabetic() => {
            let drive = char::from(drive.to_ascii_uppercase());
            format!("{LONG}{drive}:{}", path[2..].replace('/', "\\"))
        }
        _ => decoded.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_spaces_and_umlauts_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new("/tmp/my project/hällo wörld/füß.rs");
        let uri = path_to_uri(path);
        assert_eq!(uri, "file:///tmp/my%20project/h%C3%A4llo%20w%C3%B6rld/f%C3%BC%C3%9F.rs");
        let back = uri_to_path(&uri).ok_or("should decode")?;
        assert_eq!(back, path);
        assert_eq!(
            uri_to_path("file:///tmp/my project/hällo wörld/füß.rs").as_deref(),
            Some(path)
        );
        Ok(())
    }

    #[test]
    fn windows_drive_letters_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        let uri = encode_file_uri_str(r"\\?\c:\Home\Jörg\my project\main.rs", true);
        assert_eq!(uri, "file:///C:/Home/J%C3%B6rg/my%20project/main.rs");
        let decoded = decode_file_uri_bytes(&uri).ok_or("should decode")?;
        let text = String::from_utf8(decoded)?;
        assert_eq!(windows_path(&text), r"\\?\C:\Home\Jörg\my project\main.rs");

        let encoded_colon = decode_file_uri_bytes("file:///c%3A/Home/J%C3%B6rg/my%20project/main.rs")
            .ok_or("should decode encoded colon")?;
        assert_eq!(
            windows_path(&String::from_utf8(encoded_colon)?),
            r"\\?\C:\Home\Jörg\my project\main.rs"
        );
        Ok(())
    }

    #[test]
    fn rejects_invalid_or_remote_uris() {
        assert_eq!(uri_to_path("http://example.com/a.rs"), None);
        assert_eq!(uri_to_path("file://remote/a.rs"), None);
        assert_eq!(uri_to_path("file:///tmp/bad%ZZ.rs"), None);
        assert_eq!(uri_to_path("file:///tmp/bad%2"), None);
    }

    #[test]
    fn relative_path_drops_files_outside_folder() {
        let folder = Path::new("/proj");
        assert_eq!(
            relative_path(folder, Path::new("/proj/src/lib.rs")).as_deref(),
            Some("src/lib.rs")
        );
        assert_eq!(relative_path(folder, Path::new("/other/lib.rs")), None);
        assert_eq!(relative_path(folder, folder), None);
    }
}
