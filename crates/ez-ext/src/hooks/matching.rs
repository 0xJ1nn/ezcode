//! Which tools a hook is for.

use std::io;

use grep_regex::RegexMatcher;
use grep_searcher::{Searcher, Sink, SinkMatch};

/// Whether `matcher` means something that goes by any of `names`. `Err` says why that cannot be told.
pub(super) fn fits(matcher: &str, names: &[String]) -> Result<bool, String> {
    if names.is_empty() || matcher.is_empty() || matcher == "*" {
        return Ok(true);
    }
    let plain = |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '_' | '-' | ' ' | ',' | '|');
    if matcher.chars().all(plain) {
        let mut wanted = matcher.split(['|', ',']).map(str::trim);
        return Ok(wanted.any(|one| names.iter().any(|name| name == one)));
    }
    let pattern = RegexMatcher::new(matcher)
        .map_err(|_| format!("the matcher `{matcher}` is no regular expression, so its hooks run for every tool"))?;
    let found = names.iter().any(|name| {
        let mut found = Found(false);
        let _ = Searcher::new().search_slice(&pattern, name.as_bytes(), &mut found);
        found.0
    });
    Ok(found)
}

struct Found(bool);

impl Sink for Found {
    type Error = io::Error;

    fn matched(&mut self, _searcher: &Searcher, _found: &SinkMatch<'_>) -> Result<bool, io::Error> {
        self.0 = true;
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::fits;

    #[test]
    fn a_matcher_is_a_list_of_names_or_an_expression() {
        let shell = ["shell".to_owned(), "Bash".to_owned()];
        let outside = ["mcp__linear__create_issue".to_owned()];
        for (matcher, names, fit) in [
            ("", &shell[..], true),
            ("*", &shell, true),
            ("Bash", &shell, true),
            ("shell", &shell, true),
            ("Edit|Bash", &shell, true),
            ("Edit, Write", &shell, false),
            ("Bas", &shell, false),
            ("^Bas", &shell, true),
            ("mcp__linear", &outside, false),
            ("mcp__linear__.*", &outside, true),
            ("mcp__.*__delete", &outside, false),
            ("anything", &[], true),
        ] {
            assert_eq!(fits(matcher, names), Ok(fit), "{matcher}");
        }
        assert!(fits("(", &shell).is_err());
    }
}
