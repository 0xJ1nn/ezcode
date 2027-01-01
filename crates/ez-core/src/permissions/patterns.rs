//! How a rule is matched against what a call asks for.

/// Matches the site apart from the page, so a `*` for one cannot reach into the other.
pub(super) fn matches_address(pattern: &str, target: &str) -> bool {
    let pattern = pattern.strip_prefix("web ").unwrap_or(pattern);
    let (Some((site, page)), Some((asked_site, asked_page))) = (address(pattern), address(target)) else {
        return wildcard_match(pattern, target);
    };
    wildcard_match(&site, &asked_site) && wildcard_match(page, asked_page)
}

/// An address as its site, in small letters, and the rest from the first slash on.
fn address(text: &str) -> Option<(String, &str)> {
    let start = text.find("://")? + 3;
    let end = text[start..]
        .find(['/', '\\', '?', '#'])
        .map_or(text.len(), |at| start + at);
    Some((text[..end].to_ascii_lowercase(), &text[end..]))
}

/// Simple `*` glob matcher supporting prefix, suffix, and contains patterns.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut rest = text;
    if let Some(first) = parts.first()
        && !first.is_empty()
    {
        let Some(after) = rest.strip_prefix(first) else {
            return false;
        };
        rest = after;
    }
    let last_idx = parts.len() - 1;
    for part in &parts[1..last_idx] {
        if part.is_empty() {
            continue;
        }
        let Some(pos) = rest.find(part) else {
            return false;
        };
        rest = &rest[pos + part.len()..];
    }
    if let Some(last) = parts.last()
        && !last.is_empty()
    {
        return rest.ends_with(last);
    }
    true
}
