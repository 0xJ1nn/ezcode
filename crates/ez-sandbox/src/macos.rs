//! The fence on macOS: a Seatbelt profile for `sandbox-exec`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::places::{escaped, git_folders, keys, own_cache, pattern};
use crate::{Fence, Fenced, RUNS_LATER};

const PROGRAM: &str = "/usr/bin/sandbox-exec";
const BASE: &str = include_str!("base.sbpl");

/// A profile cannot be applied inside another sandbox, so it is tried.
pub(crate) fn works() -> bool {
    let tried = Command::new(PROGRAM)
        .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    tried.is_ok_and(|status| status.success())
}

pub(crate) fn wrap(fence: &Fence, program: &str, args: &[String]) -> Fenced {
    let head = ["-p".to_owned(), profile(fence), program.to_owned()];
    Fenced {
        program: PROGRAM.to_owned(),
        args: head.into_iter().chain(args.iter().cloned()).collect(),
        env: Vec::new(),
    }
}

fn profile(fence: &Fence) -> String {
    let root = fence.root.canonicalize().unwrap_or_else(|_| fence.root.clone());
    let git = git_folders(&root);
    let temporary = fence.temporary.iter().filter_map(|place| place.canonicalize().ok());
    let temporary: Vec<PathBuf> = temporary.collect();
    let cache = own_cache(&fence.home);
    let below = |place: &Path| escaped(&place.display().to_string());
    let mut rules = Vec::new();
    for place in std::iter::once(&root).chain(&git).chain(&temporary).chain(&cache) {
        rules.push(format!("(allow file-write* (subpath {}))", text(place)));
    }
    // Sockets as files, for tools that talk to a helper of their own. Those of other programs stay closed.
    for place in std::iter::once(&root).chain(temporary.first()) {
        let place = text(place);
        rules.push(format!(
            "(allow network-bind network-inbound (local unix-socket (subpath {place})))"
        ));
        rules.push(format!(
            "(allow network-outbound (remote unix-socket (subpath {place})))"
        ));
    }
    // Git runs its hooks and what its config names. The folder itself stays put, so it cannot be swapped.
    let runs = r"(hooks|config|config\.worktree|commondir|gitdir|modules|worktrees)(/|$)";
    let own = below(&root);
    rules.push(format!(
        r##"(deny file-write* (regex #"^{own}/(.*/)?\.git/(.*/)?{runs}"))"##
    ));
    rules.push(format!(
        r##"(deny file-write-create file-write-unlink (regex #"^{own}/(.*/)?\.git$"))"##
    ));
    for place in &git {
        rules.push(format!(r##"(deny file-write* (regex #"^{}/{runs}"))"##, below(place)));
    }
    let later: Vec<String> = RUNS_LATER.iter().map(|name| escaped(name)).collect();
    rules.push(format!(
        r##"(deny file-write* (regex #"^{own}/({})(/|$)"))"##,
        later.join("|")
    ));
    for place in keys(&fence.home) {
        rules.push(format!("(deny file-read* file-write* (subpath {}))", text(&place)));
    }
    for place in fence.readable.iter().filter_map(|place| place.canonicalize().ok()) {
        rules.push(format!("(allow file-read* (subpath {}))", text(&place)));
    }
    for rule in &fence.closed {
        let rule = rule.replace(['"', '\n'], "*");
        let whole = pattern(&rule);
        rules.push(format!(
            r##"(deny file-read-data file-write* (regex #"^{own}/{whole}$"))"##
        ));
        // A folder that gets another name would take its closed files out of the rule. A rule that starts with
        // `*/` holds in every folder, whatever its name.
        for (at, _) in rule.match_indices('/').filter(|(at, _)| rule[..*at] != *"*") {
            let folder = pattern(&rule[..at]);
            rules.push(format!(
                r##"(deny file-write-unlink (require-all (vnode-type DIRECTORY) (regex #"^{own}/{folder}$")))"##
            ));
        }
    }
    format!("{BASE}\n{}\n", rules.join("\n"))
}

/// A path as a string of the profile language.
fn text(path: &Path) -> String {
    let path = path.display().to_string();
    format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
}
