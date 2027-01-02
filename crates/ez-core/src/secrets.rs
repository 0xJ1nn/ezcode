//! Secret storage backed by the OS keychain (macOS Keychain, Linux secret-tool or Windows Credential Manager).

use std::collections::BTreeMap;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use thiserror::Error;

#[cfg(target_os = "macos")]
use crate::keychain_answers::{absent_or_error, quoted};
#[cfg(target_os = "linux")]
use crate::keychain_answers::{no_answer, no_secret_tool, store_result};

const SERVICE_NAME: &str = "ezcode";

/// Whether this process has found no keyring. From then on a key in a variable is used without asking first.
static NO_KEYRING: AtomicBool = AtomicBool::new(false);

/// Errors returned by a secret store without exposing any stored value.
#[derive(Debug, Error)]
pub enum SecretError {
    /// The underlying keychain backend returned an error or is unavailable.
    #[error("keychain error for {account}: {message}")]
    Backend {
        /// Provider or credential label.
        account: String,
        /// Non-secret explanation.
        message: String,
    },
}

/// Abstract secret store so tests use an in-memory map and never touch the OS keychain.
pub trait SecretStore: Send + Sync {
    /// Reads the secret for `account`, returning `None` when absent.
    fn get(&self, account: &str) -> Result<Option<String>, SecretError>;
    /// Stores `secret` under `account`.
    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError>;
    /// Removes `account` from the store when present.
    fn delete(&self, account: &str) -> Result<(), SecretError>;
}

/// In-memory secret store intended for unit and integration tests.
#[derive(Debug, Default)]
pub struct MemoryStore {
    values: Mutex<BTreeMap<String, String>>,
}

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        let guard = self.values.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard.get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
        let mut guard = self.values.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        let mut guard = self.values.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.remove(account);
        Ok(())
    }
}

/// OS keychain store using `/usr/bin/security` on macOS, `secret-tool` on Linux and Windows Credential Manager on Windows.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeychainStore;

impl KeychainStore {
    /// Returns the conventional environment variable name for a provider's API key.
    pub fn env_var_for(provider: &str) -> Option<String> {
        crate::env_key::env_var_for(provider)
    }

    /// The variable a provider's key is read from, which `key_env` in the config can name.
    pub fn variable(provider: &str, key_env: Option<&str>) -> Option<String> {
        crate::env_key::variable(provider, key_env)
    }

    /// Resolves a provider key from the OS keychain first, falling back to its variable in the environment `env` reads.
    pub fn resolve_provider_key<'a>(&self, provider: &str, env: impl Fn(&str) -> Option<&'a str>) -> Option<String> {
        self.resolve_provider_key_with(provider, None, env)
    }

    /// Resolves a provider key with an optional configured variable name, keychain first.
    pub fn resolve_provider_key_with<'a>(
        &self,
        provider: &str,
        key_env: Option<&str>,
        env: impl Fn(&str) -> Option<&'a str>,
    ) -> Option<String> {
        let variable = Self::key_in_env_with(provider, key_env, env);
        // A keyring that is broken can take half a minute to say so, which is too long before every turn.
        if variable.is_some() && NO_KEYRING.load(Ordering::Relaxed) {
            return variable;
        }
        match self.get(provider) {
            Ok(Some(value)) if !value.trim().is_empty() => Some(value),
            Ok(_) => variable,
            Err(_) => {
                NO_KEYRING.store(true, Ordering::Relaxed);
                variable
            }
        }
    }

    /// The key in the provider's variable alone, without asking the keychain.
    pub fn key_in_env<'a>(provider: &str, env: impl Fn(&str) -> Option<&'a str>) -> Option<String> {
        Self::key_in_env_with(provider, None, env)
    }

    /// The key in the configured variable, or the provider's variable when none is configured.
    pub fn key_in_env_with<'a>(
        provider: &str,
        key_env: Option<&str>,
        env: impl Fn(&str) -> Option<&'a str>,
    ) -> Option<String> {
        crate::env_key::key_in_env_with(provider, key_env, env)
    }

    /// The matched variable name and key from the configured variable or the provider's standard variables.
    pub fn key_in_env_named_with<'a>(
        provider: &str,
        key_env: Option<&str>,
        env: impl Fn(&str) -> Option<&'a str>,
    ) -> Option<(String, String)> {
        crate::env_key::env_match_with(provider, key_env, env)
    }
}

/// The keychain account for a provider; the Responses alias shares OpenAI's key.
fn key_account(provider: &str) -> &str {
    match provider {
        "openai-responses" => "openai",
        other => other,
    }
}

/// Refuses account names that a command-line tool could read as an option.
fn check_account(account: &str) -> Result<(), SecretError> {
    if account.starts_with('-') {
        return Err(SecretError::Backend {
            account: account.to_owned(),
            message: "an account name cannot start with `-`".to_owned(),
        });
    }
    Ok(())
}

impl SecretStore for KeychainStore {
    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        let account = key_account(account);
        // No key can have been saved under such a name, and the keychain itself is fine.
        if check_account(account).is_err() {
            return Ok(None);
        }
        #[cfg(target_os = "macos")]
        {
            let output = Command::new("/usr/bin/security")
                .args(["find-generic-password", "-s", SERVICE_NAME, "-a", account, "-w"])
                .output()
                .map_err(|error| SecretError::Backend {
                    account: account.to_owned(),
                    message: error.to_string(),
                })?;
            if !output.status.success() {
                return absent_or_error(account, output.status.code(), &output.stderr).map(|()| None);
            }
            let value = String::from_utf8_lossy(&output.stdout).trim_end().to_owned();
            Ok(Some(value).filter(|v| !v.is_empty()))
        }
        #[cfg(target_os = "linux")]
        {
            let output = Command::new("secret-tool")
                .args(["lookup", "service", SERVICE_NAME, "account", account])
                .output()
                .map_err(|error| no_secret_tool(account, &error))?;
            if !output.status.success() {
                return no_answer(account, &output.stderr);
            }
            let value = String::from_utf8_lossy(&output.stdout).trim_end().to_owned();
            Ok(Some(value).filter(|v| !v.is_empty()))
        }
        #[cfg(target_os = "windows")]
        {
            ez_sandbox::win_cred::read(&format!("{SERVICE_NAME}:{account}")).map_err(|message| SecretError::Backend {
                account: account.to_owned(),
                message,
            })
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = account;
            Ok(None)
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
        let account = key_account(account);
        check_account(account)?;
        #[cfg(target_os = "macos")]
        {
            use std::io::Write;
            let failed = |message: String| SecretError::Backend {
                account: account.to_owned(),
                message,
            };
            if account.contains('\n') || secret.contains('\n') {
                return Err(failed("a key is one line".to_owned()));
            }
            // Sent through its input: any program can read the arguments of another one.
            let mut child = Command::new("/usr/bin/security")
                .arg("-i")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|error| failed(error.to_string()))?;
            if let Some(mut stdin) = child.stdin.take() {
                let line = format!(
                    "add-generic-password -U -s {SERVICE_NAME} -a {} -w {}\n",
                    quoted(account),
                    quoted(secret)
                );
                stdin
                    .write_all(line.as_bytes())
                    .map_err(|error| failed(error.to_string()))?;
            }
            let status = child.wait().map_err(|error| failed(error.to_string()))?;
            if !status.success() {
                return Err(SecretError::Backend {
                    account: account.to_owned(),
                    message: "security command refused to store the secret".to_owned(),
                });
            }
            Ok(())
        }
        #[cfg(target_os = "linux")]
        {
            use std::io::Write;
            let mut child = Command::new("secret-tool")
                .args(["store", "--label=ezCODE", "service", SERVICE_NAME, "account", account])
                .stdin(std::process::Stdio::piped())
                // What it prints would land on the screen ez draws.
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|error| no_secret_tool(account, &error))?;
            let written = child.stdin.take().map(|mut stdin| stdin.write_all(secret.as_bytes()));
            let output = child.wait_with_output().map_err(|error| SecretError::Backend {
                account: account.to_owned(),
                message: error.to_string(),
            })?;
            store_result(account, written.unwrap_or(Ok(())), &output)
        }
        #[cfg(target_os = "windows")]
        {
            let failed = |message: String| SecretError::Backend {
                account: account.to_owned(),
                message,
            };
            if account.contains('\n') || secret.contains('\n') {
                return Err(failed("a key is one line".to_owned()));
            }
            ez_sandbox::win_cred::write(&format!("{SERVICE_NAME}:{account}"), SERVICE_NAME, secret).map_err(failed)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (account, secret);
            Err(SecretError::Backend {
                account: account.to_owned(),
                message: "OS keychain is not implemented on this platform".to_owned(),
            })
        }
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        let account = key_account(account);
        check_account(account)?;
        #[cfg(target_os = "macos")]
        {
            let output = Command::new("/usr/bin/security")
                .args(["delete-generic-password", "-s", SERVICE_NAME, "-a", account])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .output()
                .map_err(|error| SecretError::Backend {
                    account: account.to_owned(),
                    message: error.to_string(),
                })?;
            if !output.status.success() {
                return absent_or_error(account, output.status.code(), &output.stderr);
            }
            Ok(())
        }
        #[cfg(target_os = "linux")]
        {
            let output = Command::new("secret-tool")
                .args(["clear", "service", SERVICE_NAME, "account", account])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .output()
                .map_err(|error| no_secret_tool(account, &error))?;
            if !output.status.success() {
                return no_answer(account, &output.stderr).map(|_| ());
            }
            Ok(())
        }
        #[cfg(target_os = "windows")]
        {
            ez_sandbox::win_cred::delete(&format!("{SERVICE_NAME}:{account}")).map_err(|message| SecretError::Backend {
                account: account.to_owned(),
                message,
            })
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = account;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{KeychainStore, SecretError, SecretStore, check_account};

    #[test]
    fn an_account_that_starts_with_a_dash_never_reaches_the_keychain() {
        assert!(matches!(KeychainStore.get("-provider"), Ok(None)));
        let refused = KeychainStore.set("-provider", "a-key");
        assert!(matches!(refused, Err(SecretError::Backend { .. })));
        assert!(check_account("-provider").is_err());
        assert!(check_account("provider").is_ok());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn a_key_round_trips_through_windows_credential_manager() {
        let account = format!("__ez_test_{}", std::process::id());
        assert!(KeychainStore.delete(&account).is_ok());
        assert!(KeychainStore.get(&account).is_ok_and(|value| value.is_none()));
        assert!(KeychainStore.set(&account, "test-secret").is_ok());
        assert!(
            KeychainStore
                .get(&account)
                .is_ok_and(|value| value.as_deref() == Some("test-secret"))
        );
        assert!(KeychainStore.delete(&account).is_ok());
        assert!(KeychainStore.get(&account).is_ok_and(|value| value.is_none()));
        assert!(matches!(
            KeychainStore.set(&format!("{account}\n"), "test-secret"),
            Err(SecretError::Backend { .. })
        ));
    }
}
