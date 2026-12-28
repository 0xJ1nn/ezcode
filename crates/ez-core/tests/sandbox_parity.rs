use ez_core::permissions::wildcard_match;
use ez_core::{ClosedPatterns, closed_patterns, is_closed};
use ez_protocol::{PermissionMode, PermissionRules};

const PATHS: &str = concat!(
    ".env .env.local .env.staging2 .netrc id_rsa id_ecdsa id_ed25519 ",
    "api/.env deep/dir/id_rsa .ENV API/.ENV.LOCAL ",
    "ID_RSA ID_ECDSA ID_ED25519 .NETRC .env.example .env.sample .env.template .env.dist ",
    "api/.env.local.example .ENV.EXAMPLE api/.ENV.SAMPLE API/.ENV.TEMPLATE SUB/.ENV.DIST ",
    ".env.example.local api/.env secrets/id_rsa open/.env docs/.env.example notes/.env.sample ",
    "NOTES/.ENV.SAMPLE .env.d/config.json skills/a/.env certs/id_rsa app.env.local app.env.example my.netrc"
);

fn sandbox_closed(patterns: &ClosedPatterns, path: &str) -> bool {
    let folded = |text: &str| {
        if cfg!(windows) {
            text.to_ascii_lowercase()
        } else {
            text.to_owned()
        }
    };
    let path = folded(path);
    let base = path.rsplit('/').next().unwrap_or(&path).to_ascii_lowercase();
    let named = |rule: &str| wildcard_match(&rule.to_ascii_lowercase(), &base);
    let secret = patterns.secrets.iter().any(|rule| named(rule));
    let copy = patterns.copies.iter().any(|rule| named(rule));
    let allowed = patterns.allowed.iter().any(|rule| wildcard_match(&folded(rule), &path));
    let denied = patterns.denied.iter().any(|rule| wildcard_match(&folded(rule), &path));
    (secret && !copy && !allowed) || denied
}

#[test]
fn the_read_tool_and_sandbox_close_the_same_secrets() {
    let cases = [
        (PermissionMode::Build, Vec::new(), Vec::new()),
        (
            PermissionMode::Build,
            vec!["api/.env", "read secrets/id_rsa", "Open/.env"],
            vec!["docs/.env.example", "read notes/.env.sample"],
        ),
        (PermissionMode::Build, vec!["*"], vec!["docs/.env.example"]),
        (PermissionMode::Bypass, Vec::new(), vec!["certs/id_rsa"]),
    ];
    for (mode, allow, deny) in &cases {
        let rules = PermissionRules {
            mode: *mode,
            sandbox: true,
            allow: allow.iter().map(|rule| (*rule).to_owned()).collect(),
            deny: deny.iter().map(|rule| (*rule).to_owned()).collect(),
        };
        let patterns = closed_patterns(&rules);
        for path in PATHS.split_whitespace() {
            assert_eq!(
                is_closed(&rules, path),
                sandbox_closed(&patterns, path),
                "{path} with {mode:?} allow {allow:?} deny {deny:?}"
            );
        }
    }
}

#[test]
fn only_the_read_tool_asks_about_certificates() {
    let rules = PermissionRules {
        mode: PermissionMode::Build,
        sandbox: true,
        ..PermissionRules::default()
    };
    let patterns = closed_patterns(&rules);
    for path in ["app.env.local", "my.netrc", "id_rsa.pub"] {
        assert!(!is_closed(&rules, path), "{path} only looks like a secret");
    }
    for path in ["server.pem", "certs/server.key", "SECRET.KEY", "deep/dir/private.p8"] {
        assert!(is_closed(&rules, path), "{path} for the read tool");
        assert!(!sandbox_closed(&patterns, path), "{path} for a command");
    }
}
