//! Minimal HTML-to-Markdown converter for the `web` tool, with no extra dependencies.

/// Converts HTML into readable Markdown, stripping scripts, styles, and navigation chrome.
pub(crate) fn html_to_markdown(html: &str) -> String {
    let mut out = String::new();
    let mut skip_depth = 0usize;
    let mut skip_tag: Option<&'static str> = None;
    let mut pos = 0usize;
    let bytes = html.as_bytes();
    while pos < bytes.len() {
        if bytes[pos] == b'<' {
            let Some(rel_end) = html[pos..].find('>') else {
                break;
            };
            let raw_tag = html[pos + 1..pos + rel_end].trim();
            pos += rel_end + 1;
            handle_tag(raw_tag, &mut out, &mut skip_depth, &mut skip_tag);
            continue;
        }
        let next_lt = html[pos..].find('<').map_or(html.len(), |off| pos + off);
        if skip_depth == 0 {
            let decoded = decode_entities(&html[pos..next_lt]);
            push_text(&mut out, &decoded);
        }
        pos = next_lt;
    }
    collapse_blank_lines(&out)
}

fn handle_tag(raw: &str, out: &mut String, skip_depth: &mut usize, skip_tag: &mut Option<&'static str>) {
    let closing = raw.starts_with('/');
    let body = raw.strip_prefix('/').unwrap_or(raw);
    let name = body
        .split(|ch: char| ch.is_ascii_whitespace() || ch == '/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if let Some(active) = *skip_tag {
        if name == active {
            if closing {
                *skip_depth = skip_depth.saturating_sub(1);
                if *skip_depth == 0 {
                    *skip_tag = None;
                }
            } else if !raw.ends_with('/') {
                *skip_depth += 1;
            }
        }
        return;
    }
    if !closing && let Some(tag) = skipped_tag(&name) {
        *skip_tag = Some(tag);
        *skip_depth = 1;
        return;
    }
    emit_tag_markdown(&name, closing, out);
}

fn skipped_tag(name: &str) -> Option<&'static str> {
    match name {
        "script" => Some("script"),
        "style" => Some("style"),
        "noscript" => Some("noscript"),
        "svg" => Some("svg"),
        _ => None,
    }
}

fn emit_tag_markdown(name: &str, closing: bool, out: &mut String) {
    match (name, closing) {
        ("h1", false) => ensure_newlines(out, "\n\n# "),
        ("h2", false) => ensure_newlines(out, "\n\n## "),
        ("h3", false) => ensure_newlines(out, "\n\n### "),
        ("h4" | "h5" | "h6", false) => ensure_newlines(out, "\n\n#### "),
        ("title" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "div" | "section" | "article", true) => {
            ensure_newlines(out, "\n\n");
        }
        ("br", _) => out.push('\n'),
        ("li", false) => ensure_newlines(out, "\n- "),
        ("pre", false) => ensure_newlines(out, "\n\n```\n"),
        ("pre", true) => ensure_newlines(out, "\n```\n\n"),
        ("code", _) => out.push('`'),
        ("strong" | "b", _) => out.push_str("**"),
        ("em" | "i", _) => out.push('*'),
        ("tr", true) => out.push('\n'),
        ("td" | "th", false) => out.push_str(" | "),
        _ => {}
    }
}

fn ensure_newlines(out: &mut String, marker: &str) {
    if out.is_empty() {
        out.push_str(marker.trim_start_matches('\n'));
        return;
    }
    let trimmed = out.trim_end_matches([' ', '\t']);
    out.truncate(trimmed.len());
    out.push_str(marker);
}

fn push_text(out: &mut String, text: &str) {
    let mut prev_space = out.ends_with([' ', '\n', '\t']);
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
            continue;
        }
        out.push(ch);
        prev_space = false;
    }
}

fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..semi];
        if let Some(decoded) = match_entity(entity) {
            out.push_str(decoded);
            rest = &after[semi + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn match_entity(entity: &str) -> Option<&'static str> {
    match entity {
        "amp" => Some("&"),
        "lt" => Some("<"),
        "gt" => Some(">"),
        "quot" => Some("\""),
        "apos" | "#39" => Some("'"),
        "nbsp" => Some(" "),
        _ => None,
    }
}

fn collapse_blank_lines(input: &str) -> String {
    let mut out = Vec::new();
    let mut blank_run = 0usize;
    for raw in input.lines() {
        let line = raw.trim();
        if line.is_empty() {
            blank_run += 1;
            if blank_run == 1 && !out.is_empty() {
                out.push(String::new());
            }
            continue;
        }
        blank_run = 0;
        out.push(line.to_owned());
    }
    out.join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::html_to_markdown;

    #[test]
    fn converts_headings_lists_and_strips_scripts() {
        let html = "<html><head><title>Docs</title><style>body{color:red}</style></head><body>\
                    <script>alert('x')</script><h1>Title</h1>\
                    <p>Hello <strong>world</strong> &amp; friends.</p>\
                    <ul><li>One</li><li>Two</li></ul></body></html>";
        assert_eq!(
            html_to_markdown(html),
            "Docs\n\n# Title\n\nHello **world** & friends.\n\n- One\n- Two"
        );
    }
}
