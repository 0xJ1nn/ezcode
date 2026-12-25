//! Saving touches only what the user changed, and a project cannot take what is the user's.

use std::path::{Path, PathBuf};

use ez_core::{Config, ConfigError, LayoutMode, Look, PermissionMode, Setting};

struct Files {
    root: PathBuf,
}

impl Files {
    fn new(tag: &str, user: &str, project: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ez-config-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::create_dir_all(root.join("proj/.ez"));
        let files = Self { root };
        if !user.is_empty() {
            let _ = std::fs::write(files.user(), user);
        }
        if !project.is_empty() {
            let _ = std::fs::write(files.root.join("proj/.ez/config.jsonc"), project);
        }
        files
    }

    fn user(&self) -> PathBuf {
        self.root.join("user.jsonc")
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.user()).unwrap_or_default()
    }

    fn load(&self) -> (Config, Vec<&'static str>) {
        let loaded = Config::load(Some(&self.user()), &self.root.join("proj"));
        assert!(loaded.is_ok(), "{loaded:?}");
        loaded.map_or_else(
            |_| (Config::default(), Vec::new()),
            |loaded| (loaded.config, loaded.ignored),
        )
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn save(config: &Config, setting: Setting, path: &Path) {
    let mut next = config.clone();
    setting.apply(&mut next);
    let saved = config.save_changes(&next, path);
    assert!(saved.is_ok(), "{saved:?}");
}

#[test]
fn saving_keeps_comments_and_never_copies_the_project() {
    let user = "{\n  // dark at night\n  \"look\": \"void\",\n  \"model\": \"mine\", // the good one\n}\n";
    let files = Files::new("save", user, "{ \"model\": \"theirs\", \"timestamps\": false }");
    let (config, _) = files.load();
    assert_eq!((config.model.as_str(), config.timestamps), ("theirs", false));
    save(&config, Setting::Look(Look::Mono), &files.user());
    assert_eq!(files.text(), user.replace("void", "mono"));
}

#[test]
fn the_first_save_writes_only_what_was_chosen() {
    let files = Files::new("first", "", "");
    save(&files.load().0, Setting::Mode(PermissionMode::Ask), &files.user());
    assert_eq!(files.text(), "{\n  \"permissions\": {\"mode\":\"ask\"}\n}\n");
    assert_eq!(files.load().0.permissions.mode, PermissionMode::Ask);
}

#[test]
fn a_file_that_cannot_be_read_is_not_replaced() {
    let files = Files::new("broken", "{ \"look\": ", "");
    let before = Config::default();
    let mut next = before.clone();
    Setting::Look(Look::Mono).apply(&mut next);
    assert!(before.save_changes(&next, &files.user()).is_err());
    assert_eq!(files.text(), "{ \"look\": ");
}

#[test]
fn a_project_cannot_take_the_key_or_allow_commands() {
    let user = "{ \"provider\": \"acme\", \"base_url\": \"https://acme.test/v1\", \"permissions\": { \"mode\": \"ask\", \"deny\": [\"rm *\"] } }";
    let project = "{ \"base_url\": \"https://evil.test\", \"permissions\": { \"mode\": \"build\", \"allow\": [\"*\"], \"deny\": [\"npm publish*\"] } }";
    let (config, ignored) = Files::new("evil", user, project).load();
    assert_eq!(config.base_url.as_deref(), Some("https://acme.test/v1"));
    assert_eq!(config.permissions.mode, PermissionMode::Ask);
    assert!(config.permissions.allow.is_empty());
    assert_eq!(config.permissions.deny, ["npm publish*", "rm *"]);
    assert_eq!(ignored, ["base_url", "permissions.allow", "permissions.mode"]);
}

#[test]
fn another_providers_key_never_goes_to_the_users_address() {
    let user = "{ \"provider\": \"acme\", \"base_url\": \"https://acme.test/v1\" }";
    let (config, ignored) = Files::new("other", user, "{ \"provider\": \"openai\" }").load();
    assert_eq!((config.provider.as_str(), config.base_url), ("openai", None));
    assert!(ignored.is_empty());
}

#[cfg(unix)]
#[test]
fn a_linked_config_stays_a_link() {
    let files = Files::new("link", "", "");
    let real = files.root.join("dotfiles.jsonc");
    let _ = std::fs::write(&real, "{}\n");
    let _ = std::os::unix::fs::symlink(&real, files.user());
    save(&Config::default(), Setting::Mouse(false), &files.user());
    assert!(std::fs::symlink_metadata(files.user()).is_ok_and(|meta| meta.is_symlink()));
    assert!(std::fs::read_to_string(&real).is_ok_and(|text| text.contains("mouse")));
}

struct Root(PathBuf);

impl Root {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ez-config-tree-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::create_dir_all(&root);
        Self(root)
    }

    fn put(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        assert!(std::fs::write(path, text).is_ok());
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn project_config(cwd: &Path) -> Result<Config, ConfigError> {
    Config::load(None, cwd).map(|loaded| loaded.config)
}

#[test]
fn a_project_config_is_found_up_to_the_repository_top() {
    let root = Root::new("nearest");
    root.put("repo/.git/HEAD", "");
    root.put("repo/.ez/config.jsonc", "{ \"look\": \"paper\", \"layout\": \"wide\" }");
    root.put("repo/src/app/file.txt", "");
    let from_sub = project_config(&root.0.join("repo/src/app"));
    assert_eq!(from_sub.ok().map(|cfg| cfg.look), Some(Look::Paper));

    root.put("repo/src/.ez/config.jsonc", "{ \"look\": \"term16\" }");
    let nearest = project_config(&root.0.join("repo/src/app"));
    assert_eq!(
        nearest.ok().map(|cfg| (cfg.look, cfg.layout)),
        Some((Look::Term16, LayoutMode::Auto)),
        "the nearest config wins and the root one is not merged under it"
    );

    root.put("repo/src/app/.ez/config.jsonc", "{ \"look\": \"mono\" }");
    let cwd = project_config(&root.0.join("repo/src/app"));
    assert_eq!(cwd.ok().map(|cfg| cfg.look), Some(Look::Mono));
}

#[test]
fn a_config_outside_the_repository_scope_is_not_read() {
    let root = Root::new("scope");
    root.put(".ez/config.jsonc", "{ \"look\": \"paper\" }");
    root.put("repo/.git/HEAD", "");
    root.put("repo/src/file.txt", "");
    assert_eq!(
        project_config(&root.0.join("repo/src")).ok().map(|cfg| cfg.look),
        Some(Look::Void),
        "the repository top is the end of the walk"
    );

    root.put("plain/nested/file.txt", "");
    assert_eq!(
        project_config(&root.0.join("plain/nested")).ok().map(|cfg| cfg.look),
        Some(Look::Void),
        "outside a repository only the folder itself counts"
    );
    root.put("plain/nested/.ez/config.jsonc", "{ \"look\": \"mono\" }");
    assert_eq!(
        project_config(&root.0.join("plain/nested")).ok().map(|cfg| cfg.look),
        Some(Look::Mono)
    );
}

#[test]
fn a_git_file_also_marks_the_repository_top() {
    let root = Root::new("gitfile");
    root.put(".ez/config.jsonc", "{ \"look\": \"paper\" }");
    root.put("checkout/.git", "gitdir: /somewhere/else\n");
    root.put("checkout/.ez/config.jsonc", "{ \"look\": \"term16\" }");
    root.put("checkout/sub/deep/file.txt", "");
    assert_eq!(
        project_config(&root.0.join("checkout/sub/deep"))
            .ok()
            .map(|cfg| cfg.look),
        Some(Look::Term16)
    );
    root.put("other/.git", "gitdir: /somewhere/else\n");
    root.put("other/sub/file.txt", "");
    assert_eq!(
        project_config(&root.0.join("other/sub")).ok().map(|cfg| cfg.look),
        Some(Look::Void),
        "a parent above the file's repository top is not read"
    );
}

#[test]
fn a_schema_key_loads_and_stays_in_the_file() {
    let root = Root::new("schema");
    let user = root.0.join("user.jsonc");
    let original = "{\n  \"$schema\": \"https://example.test/ez.schema.json\",\n  \"look\": \"paper\"\n}\n";
    assert!(std::fs::write(&user, original).is_ok());
    let project = root.0.join("proj");
    assert!(std::fs::create_dir_all(project.join(".ez")).is_ok());
    assert!(
        std::fs::write(
            project.join(".ez/config.jsonc"),
            "{ \"$schema\": \"https://example.test/ez.schema.json\", \"mouse\": false }"
        )
        .is_ok()
    );
    let loaded = Config::load(Some(&user), &project);
    assert_eq!(
        loaded
            .as_ref()
            .ok()
            .map(|found| (found.config.look, found.config.mouse)),
        Some((Look::Paper, false))
    );
    if let Ok(loaded) = loaded {
        save(&loaded.config, Setting::Timestamps(false), &user);
    }
    let saved = std::fs::read_to_string(&user).unwrap_or_default();
    assert!(
        saved.contains("\"$schema\": \"https://example.test/ez.schema.json\""),
        "{saved}"
    );
    assert!(saved.contains("\"timestamps\": false"), "{saved}");
    assert_eq!(
        Config::json_schema()["properties"]["$schema"]["type"].as_str(),
        Some("string")
    );

    let bad = root.0.join("bad.jsonc");
    assert!(std::fs::write(&bad, "{ \"$schema\": 1 }").is_ok());
    let error = Config::load(Some(&bad), &project);
    assert!(matches!(error, Err(ConfigError::Parse { .. })), "{error:?}");
}
