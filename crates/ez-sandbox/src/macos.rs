//! The fence on macOS: a Seatbelt profile for `sandbox-exec`.

use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};

#[cfg(target_os = "macos")]
use crate::Fenced;
use crate::places::{escaped, git_folders, keys, own_cache, pattern, pattern_any_case};
use crate::{Fence, RUNS_LATER};

#[cfg(target_os = "macos")]
const PROGRAM: &str = "/usr/bin/sandbox-exec";
const BASE: &str = include_str!("base.sbpl");

/// A profile cannot be applied inside another sandbox, so it is tried.
#[cfg(target_os = "macos")]
pub(crate) fn works() -> bool {
    let tried = Command::new(PROGRAM)
        .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    tried.is_ok_and(|status| status.success())
}

#[cfg(target_os = "macos")]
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
    let temporary: Vec<PathBuf> = fence.temporary.iter().filter_map(|p| p.canonicalize().ok()).collect();
    let cache = own_cache(&fence.home);
    let own = escaped(&root.display().to_string());
    let mut rules = Vec::new();
    let writable = std::iter::once(&root).chain(&git).chain(&temporary).chain(&cache);
    rules.extend(place_rules(writable, "allow file-write*"));
    // Sockets as files, for tools that talk to a helper of their own. Those of other programs stay closed.
    for place in std::iter::once(&root).chain(temporary.first()) {
        let scope = format!("(subpath {})", text(place));
        for kind in [
            "network-bind network-inbound (local unix-socket",
            "network-outbound (remote unix-socket",
        ] {
            rules.push(format!("(allow {kind} {scope}))"));
        }
    }
    // Git runs its hooks and what its config names. The folder itself stays put, so it cannot be swapped.
    let runs = r"(hooks|config|config\.worktree|commondir|gitdir|modules|worktrees)(/|$)";
    let git_path = format!("^{own}/(.*/)?\\.git");
    let regex = format!("(regex #\"{git_path}/(.*/)?{runs}\")");
    rules.push(format!("(deny file-write* {regex})"));
    let regex = format!("(regex #\"{git_path}$\")");
    rules.push(format!("(deny file-write-create file-write-unlink {regex})"));
    for place in &git {
        let place = escaped(&place.display().to_string());
        rules.push(format!(r##"(deny file-write* (regex #"^{place}/{runs}"))"##));
    }
    let later: Vec<String> = RUNS_LATER.iter().map(|name| escaped(name)).collect();
    let regex = format!("(regex #\"^{own}/({})(/|$)\")", later.join("|"));
    rules.push(format!("(deny file-write* {regex})"));
    let key_places = keys(&fence.home);
    rules.extend(place_rules(key_places.clone(), "deny file-read* file-write*"));
    let readable: Vec<PathBuf> = fence.readable.iter().filter_map(|p| p.canonicalize().ok()).collect();
    rules.extend(place_rules(readable.clone(), "allow file-read*"));
    // Where a link to such a folder leads may be known. What is behind it stays closed.
    for link in key_places.iter().filter(|place| place.is_symlink()) {
        if let Ok(target) = link.canonicalize()
            && readable.iter().any(|folder| folder.starts_with(&target))
        {
            rules.push(format!("(allow file-read-metadata (literal {}))", text(link)));
        }
    }
    let hidden = key_places
        .into_iter()
        .filter(|place| readable.iter().any(|folder| place.starts_with(folder)));
    rules.extend(place_rules(hidden, "deny file-read* file-write*"));
    if let Some(rule) = secret_rule(fence, &own) {
        rules.push(rule);
    }
    rules.extend(denied_rules(&fence.denied, &own));
    format!("{BASE}\n{}\n", rules.join("\n"))
}

/// A regular expression for a secret or copy name below the project root, in either letter case.
fn name_regex(own: &str, name: &str) -> String {
    let name = name.replace(['"', '\n'], "*");
    format!(r##"(regex #"^{own}/(.*/)?{}$")"##, pattern_any_case(&name))
}

/// One deny rule for secret names, with copies and allowed paths kept open.
fn secret_rule(fence: &Fence, own: &str) -> Option<String> {
    if fence.secrets.is_empty() {
        return None;
    }
    let mut secrets = Vec::new();
    for name in &fence.secrets {
        secrets.push(name_regex(own, name));
    }
    let mut open = Vec::new();
    for name in &fence.copies {
        open.push(name_regex(own, name));
    }
    for rule in &fence.allowed {
        let rule = rule.replace(['"', '\n'], "*");
        open.push(format!(r##"(regex #"^{own}/{}$")"##, pattern(&rule)));
    }
    let secrets = format!("(require-any {})", secrets.join(" "));
    if open.is_empty() {
        return Some(format!("(deny file-read-data file-write* {secrets})"));
    }
    let kept = format!("(require-not (require-any {}))", open.join(" "));
    Some(format!(
        "(deny file-read-data file-write* (require-all {secrets} {kept}))"
    ))
}

/// Rules that keep paths a deny rule names closed, and their folders from being renamed.
fn denied_rules(denied: &[String], own: &str) -> Vec<String> {
    let mut rules = Vec::new();
    for rule in denied {
        let rule = rule.replace(['"', '\n'], "*");
        let whole = pattern(&rule);
        rules.push(format!(
            r##"(deny file-read-data file-write* (regex #"^{own}/{whole}$"))"##
        ));
        // A folder that gets another name would take its closed files out of the rule. A rule that starts with
        // `*/` holds in every folder, whatever its name.
        for (at, _) in rule.match_indices('/').filter(|(at, _)| rule[..*at] != *"*") {
            let folder = pattern(&rule[..at]);
            let check = format!(r#"(require-all (vnode-type DIRECTORY) (regex #"^{own}/{folder}$"))"#);
            rules.push(format!("(deny file-write-unlink {check})"));
        }
    }
    rules
}

/// Subpath rules for a list of places, with the operations each one gets.
fn place_rules<P: AsRef<Path>>(paths: impl IntoIterator<Item = P>, ops: &str) -> Vec<String> {
    paths
        .into_iter()
        .map(|place| format!("({ops} (subpath {}))", text(place.as_ref())))
        .collect()
}

/// A path as a string of the profile language.
fn text(path: &Path) -> String {
    let path = path.display().to_string();
    format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(all(test, unix))]
mod tests {
    use super::profile;
    use crate::Fence;

    fn at(profile: &str, needle: &str) -> usize {
        profile.find(needle).unwrap_or(usize::MAX)
    }

    #[test]
    fn profile_puts_closed_files_after_readable_places() {
        let root = std::env::temp_dir().join(format!("ez-profile-order-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let project = root.join("project");
        let home = root.join("home");
        let readable = root.join("readable");
        assert!(std::fs::create_dir_all(&project).is_ok());
        assert!(std::fs::create_dir_all(home.join(".ssh")).is_ok());
        assert!(std::fs::create_dir_all(&readable).is_ok());
        let project = project.canonicalize().unwrap_or(project);
        let home = home.canonicalize().unwrap_or(home);
        let readable = readable.canonicalize().unwrap_or(readable);
        let fence = Fence {
            root: project.clone(),
            home,
            readable: vec![readable.clone()],
            temporary: Vec::new(),
            secrets: vec![".env".to_owned()],
            copies: vec![".env*.example".to_owned()],
            allowed: vec!["open/.env".to_owned()],
            denied: vec!["secret.txt".to_owned()],
            proxy: None,
        };
        let text = profile(&fence);
        let write = at(
            &text,
            &format!("(allow file-write* (subpath \"{}\"))", project.display()),
        );
        let git = at(&text, r"(.*/)?\.git/(.*/)?");
        let later = at(&text, r"\.bash_profile");
        let keys = at(&text, "(deny file-read* file-write* (subpath ");
        let readable_allow = at(
            &text,
            &format!("(allow file-read* (subpath \"{}\"))", readable.display()),
        );
        let secret = at(&text, "(deny file-read-data file-write* (require-all");
        let denied = at(&text, r"secret\.txt");
        assert!(write < git, "{text}");
        assert!(git < later, "{text}");
        assert!(later < keys, "{text}");
        assert!(keys < readable_allow, "{text}");
        assert!(readable_allow < secret, "{text}");
        assert!(secret < denied, "{text}");
        assert!(text.contains("require-not (require-any"), "{text}");
        assert!(!text.contains("(allow file-read-data file-write*"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn profile_leaves_out_empty_secret_parts() {
        let root = std::env::temp_dir().join(format!("ez-profile-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let project = root.join("project");
        let home = root.join("home");
        assert!(std::fs::create_dir_all(&project).is_ok());
        assert!(std::fs::create_dir_all(&home).is_ok());
        let mut fence = Fence {
            root: project,
            home,
            readable: Vec::new(),
            temporary: Vec::new(),
            secrets: Vec::new(),
            copies: vec![".env*.example".to_owned()],
            allowed: vec!["open/.env".to_owned()],
            denied: Vec::new(),
            proxy: None,
        };
        let text = profile(&fence);
        assert!(!text.contains("file-read-data file-write*"), "{text}");
        fence.secrets = vec![".env".to_owned()];
        fence.copies.clear();
        fence.allowed.clear();
        let text = profile(&fence);
        assert!(
            text.contains("(deny file-read-data file-write* (require-any (regex"),
            "{text}"
        );
        assert!(!text.contains("require-not"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_key_target_in_readable_or_project_is_denied_again() {
        let root = std::env::temp_dir().join(format!("ez-profile-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let project = root.join("project");
        let home = root.join("home");
        let readable = root.join("readable");
        let inside_readable = readable.join("keys");
        let inside_project = project.join("keys");
        assert!(std::fs::create_dir_all(&inside_readable).is_ok());
        assert!(std::fs::create_dir_all(&inside_project).is_ok());
        assert!(std::fs::create_dir_all(&home).is_ok());
        let project = project.canonicalize().unwrap_or(project);
        let home = home.canonicalize().unwrap_or(home);
        let readable = readable.canonicalize().unwrap_or(readable);
        let inside_project = inside_project.canonicalize().unwrap_or(inside_project);
        let inside_readable = inside_readable.canonicalize().unwrap_or(inside_readable);
        assert!(std::os::unix::fs::symlink(&inside_project, home.join(".ssh")).is_ok());
        assert!(std::os::unix::fs::symlink(&inside_readable, home.join(".aws")).is_ok());
        let fence = Fence {
            root: project.clone(),
            home: home.clone(),
            readable: vec![readable.clone()],
            temporary: Vec::new(),
            secrets: vec![".env".to_owned()],
            copies: Vec::new(),
            allowed: Vec::new(),
            denied: Vec::new(),
            proxy: None,
        };
        let text = profile(&fence);
        let project_allow = at(
            &text,
            &format!("(allow file-write* (subpath \"{}\"))", project.display()),
        );
        let project_key = text
            .rfind(&format!(
                "(deny file-read* file-write* (subpath \"{}\"))",
                inside_project.display()
            ))
            .unwrap_or(0);
        assert!(project_allow < project_key, "{text}");
        let readable_allow = at(
            &text,
            &format!("(allow file-read* (subpath \"{}\"))", readable.display()),
        );
        let readable_key = text
            .rfind(&format!(
                "(deny file-read* file-write* (subpath \"{}\"))",
                inside_readable.display()
            ))
            .unwrap_or(0);
        assert!(readable_allow < readable_key, "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn skills_in_a_linked_key_folder_stay_readable() {
        let root = std::env::temp_dir().join(format!("ez-profile-skills-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(std::fs::create_dir_all(root.join("project")).is_ok());
        assert!(std::fs::create_dir_all(root.join("home")).is_ok());
        assert!(std::fs::create_dir_all(root.join("dotfiles/claude/skills/a")).is_ok());
        let root = root.canonicalize().unwrap_or(root);
        let project = root.join("project");
        let home = root.join("home");
        let claude = root.join("dotfiles/claude");
        let skills = claude.join("skills");
        assert!(std::os::unix::fs::symlink(&claude, home.join(".claude")).is_ok());
        let fence = Fence {
            root: project,
            home: home.clone(),
            readable: vec![home.join(".claude/skills")],
            temporary: Vec::new(),
            secrets: vec![".env".to_owned()],
            copies: vec![".env*.example".to_owned()],
            allowed: Vec::new(),
            denied: Vec::new(),
            proxy: None,
        };
        let text = profile(&fence);
        let link_deny = format!(
            "(deny file-read* file-write* (subpath \"{}\"))",
            home.join(".claude").display()
        );
        let target_deny = format!("(deny file-read* file-write* (subpath \"{}\"))", claude.display());
        let allowed = at(&text, &format!("(allow file-read* (subpath \"{}\"))", skills.display()));
        assert!(at(&text, &link_deny) < at(&text, &target_deny), "{text}");
        assert!(at(&text, &target_deny) < allowed, "{text}");
        assert_eq!(text.matches(&target_deny).count(), 1, "{text}");
        let link_allow = format!(
            "(allow file-read-metadata (literal \"{}\"))",
            home.join(".claude").display()
        );
        assert!(at(&text, &link_deny) < at(&text, &link_allow), "{text}");
        assert_ne!(at(&text, &link_allow), usize::MAX, "{text}");
        assert!(
            allowed < at(&text, "(deny file-read-data file-write* (require-all"),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
