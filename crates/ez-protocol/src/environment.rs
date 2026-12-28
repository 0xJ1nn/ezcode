//! The variables a command starts with: those of the terminal that asked for it.

use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// The environment of one terminal. Commands run far from it still see its `PATH` and its keys.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(from = "Vec<(String, String)>", into = "Vec<(String, String)>")]
pub struct Environment(Arc<[(String, String)]>);

impl Environment {
    /// The variables this process was started with. One that is not text cannot be passed on.
    pub fn current() -> Self {
        let text = |(name, value): (std::ffi::OsString, std::ffi::OsString)| {
            Some((name.into_string().ok()?, value.into_string().ok()?))
        };
        Self(std::env::vars_os().filter_map(text).collect())
    }

    /// The value of a variable.
    pub fn get(&self, name: &str) -> Option<&str> {
        let found = self.0.iter().find(|(known, _)| known == name);
        found.map(|(_, value)| value.as_str())
    }

    /// Every variable and its value.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// The variables a command may see: those whose names do not mark them as secrets.
    pub fn for_command(&self) -> impl Iterator<Item = (&str, &str)> {
        self.iter().filter(|(name, _)| !is_secret_name(name))
    }
}

/// The words in a variable's name that mean its value is a secret rather than a setting.
const SECRET_WORDS: [&str; 7] = [
    "KEY",
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "CREDENTIAL",
    "CREDENTIALS",
];

/// True when a variable's name marks it as a secret, such as `OPENROUTER_API_KEY` or `GH_TOKEN`.
pub fn is_secret_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.split(['_', '-']).any(|word| SECRET_WORDS.contains(&word))
}

impl From<Vec<(String, String)>> for Environment {
    fn from(variables: Vec<(String, String)>) -> Self {
        Self(variables.into())
    }
}

impl From<Environment> for Vec<(String, String)> {
    fn from(environment: Environment) -> Self {
        environment.0.to_vec()
    }
}

impl fmt::Debug for Environment {
    /// Names no variable: some of them are keys.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Environment({} variables)", self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use super::{Environment, is_secret_name};

    #[test]
    fn a_secret_is_known_by_its_name() {
        for name in [
            "OPENROUTER_API_KEY",
            "GH_TOKEN",
            "AWS_SECRET_ACCESS_KEY",
            "MY_PASSWORD",
            "GOOGLE_APPLICATION_CREDENTIALS",
            "API_KEY",
        ] {
            assert!(is_secret_name(name), "{name} should be secret");
        }
        for name in [
            "PATH",
            "TERM",
            "HOME",
            "SSH_AUTH_SOCK",
            "AWS_REGION",
            "EDITOR",
            "TOKENIZERS",
        ] {
            assert!(!is_secret_name(name), "{name} should be kept");
        }
    }

    #[test]
    fn commands_see_settings_but_not_keys() {
        let env = Environment::from(vec![
            ("PATH".to_owned(), "/bin".to_owned()),
            ("OPENROUTER_API_KEY".to_owned(), "sk".to_owned()),
            ("GH_TOKEN".to_owned(), "t".to_owned()),
            ("DATABASE_URL".to_owned(), "postgres://".to_owned()),
        ]);
        let names: Vec<&str> = env.for_command().map(|(name, _)| name).collect();
        assert_eq!(names, ["PATH", "DATABASE_URL"]);
    }
}
