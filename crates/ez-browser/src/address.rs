//! Which addresses may be opened. Everything not named here is refused, scripts above all.

/// Whether pages from the disk of this computer may be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Files {
    /// They may, because the user started the driver so.
    Open,
    /// They may not: a page could show any file, also one the rules of the user close.
    Closed,
}

/// The address as the browser will read it, or why it is refused.
pub(crate) fn check(address: &str, files: Files) -> Result<String, String> {
    // A browser drops these before it looks at the address, so ` java\tscript:` is a script too.
    let address: String = address
        .trim_matches(|ch: char| ch <= ' ')
        .chars()
        .filter(|ch| !matches!(ch, '\t' | '\n' | '\r'))
        .collect();
    let Some((scheme, _)) = address.split_once(':') else {
        return Err(format!("{address} is no whole address; begin with https:// or http://"));
    };
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => Ok(address),
        "about" if address.eq_ignore_ascii_case("about:blank") => Ok(address),
        "file" if files == Files::Open => Ok(address),
        "file" => Err("pages from the disk are closed; start the driver with --files to open them".to_owned()),
        "javascript" | "data" | "blob" | "vbscript" => {
            Err("this address is a script or can hold one, and running scripts is not allowed".to_owned())
        }
        _ => Err(format!("only http:// and https:// addresses are opened, not {scheme}:")),
    }
}

#[cfg(test)]
mod tests {
    use super::{Files, check};

    #[test]
    fn pages_open_and_scripts_do_not() {
        for good in [
            "https://a.example",
            "HTTP://localhost:3000/x",
            " https://a.example\n",
            "about:blank",
        ] {
            assert!(check(good, Files::Closed).is_ok(), "{good}");
        }
        for bad in [
            "javascript:alert(1)",
            " JavaScript:alert(1)",
            "java\tscript:alert(1)",
            "\u{1}javascript:alert(1)",
            "java\nscript:alert(1)",
            "data:text/html,<script>x</script>",
            "blob:https://a.example/1",
            "view-source:https://a.example",
            "chrome://settings",
            "about:config",
            "file:///etc/hosts",
            "a.example",
            "",
        ] {
            assert!(check(bad, Files::Closed).is_err(), "{bad:?}");
        }
        assert!(check("file:///tmp/a.html", Files::Open).is_ok());
        assert_eq!(
            check("ht\ntps://a.example", Files::Closed),
            Ok("https://a.example".to_owned())
        );
    }
}
