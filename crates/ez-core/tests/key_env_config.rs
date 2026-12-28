//! A provider's key variable name must be usable in the config file.

use std::path::PathBuf;

use ez_protocol::Config;

struct Place(PathBuf);

impl Place {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ez-key-env-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::create_dir_all(root.join("work"));
        Self(root)
    }

    fn load(&self, text: &str) -> Result<Config, String> {
        let user = self.0.join("config.jsonc");
        std::fs::write(&user, text).map_err(|error| error.to_string())?;
        ez_core::load_config(Some(&user), &self.0.join("work"))
            .map(|loaded| loaded.config)
            .map_err(|error| error.to_string())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_key_env_that_is_not_a_variable_is_refused_without_repeating_it() {
    for (at, bad) in ["MY-KEY", "sk-hunter2-secret", "MY KEY", "1KEY"]
        .into_iter()
        .enumerate()
    {
        let place = Place::new(&format!("bad-{at}"));
        let text = format!(r#"{{"providers":{{"acme":{{"base_url":"https://acme.test/v1","key_env":"{bad}"}}}}}}"#);
        let said = place.load(&text).err().unwrap_or_default();
        assert!(said.contains("providers.acme.key_env"), "{said}");
        assert!(said.contains("name of an environment variable"), "{said}");
        assert!(!said.contains(bad), "{bad}: {said}");
    }
}

#[test]
fn a_key_env_that_is_a_variable_is_accepted() {
    let place = Place::new("good");
    let text = r#"{"providers":{"acme":{"base_url":"https://acme.test/v1","key_env":"ACME_KEY"}}}"#;
    let config = place.load(text);
    assert_eq!(
        config
            .ok()
            .and_then(|config| config.providers.get("acme").cloned())
            .and_then(|provider| provider.key_env),
        Some("ACME_KEY".to_owned())
    );
}
