//! Secret storage backed by the OS keychain (macOS Keychain or Linux secret-tool).

use std::collections::BTreeMap;
use std::process::Command;
use std::sync::Mutex;

use thiserror::Error;

const SERVICE_NAME: &str = "ezcode";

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

/// OS keychain store using `/usr/bin/security` on macOS and `secret-tool` on Linux.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeychainStore;

impl KeychainStore {
    /// Returns the conventional environment variable name for a provider's API key.
    pub fn env_var_for(provider: &str) -> Option<&'static str> {
        match provider {
            "anthropic" => Some("ANTHROPIC_API_KEY"),
            "openai" => Some("OPENAI_API_KEY"),
            "openrouter" => Some("OPENROUTER_API_KEY"),
            "google" | "gemini" => Some("GEMINI_API_KEY"),
            "deepseek" => Some("DEEPSEEK_API_KEY"),
            "mistral" => Some("MISTRAL_API_KEY"),
            "zhipu" => Some("ZHIPU_API_KEY"),
            "moonshot" => Some("MOONSHOT_API_KEY"),
            "bedrock" => Some("AWS_BEARER_TOKEN_BEDROCK"),
            _ => None,
        }
    }

    /// Resolves a provider key from the OS keychain first, falling back to its environment variable.
    pub fn resolve_provider_key(&self, provider: &str) -> Option<String> {
        if let Ok(Some(value)) = self.get(provider)
            && !value.trim().is_empty()
        {
            return Some(value);
        }
        let env_name = Self::env_var_for(provider)?;
        std::env::var(env_name).ok().filter(|v| !v.trim().is_empty())
    }
}

impl SecretStore for KeychainStore {
    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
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
                return Ok(None);
            }
            let value = String::from_utf8_lossy(&output.stdout).trim_end().to_owned();
            Ok(Some(value).filter(|v| !v.is_empty()))
        }
        #[cfg(target_os = "linux")]
        {
            let output = Command::new("secret-tool")
                .args(["lookup", "service", SERVICE_NAME, "account", account])
                .output()
                .map_err(|error| SecretError::Backend {
                    account: account.to_owned(),
                    message: error.to_string(),
                })?;
            if !output.status.success() {
                return Ok(None);
            }
            let value = String::from_utf8_lossy(&output.stdout).trim_end().to_owned();
            return Ok(Some(value).filter(|v| !v.is_empty()));
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = account;
            Ok(None)
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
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
                .spawn()
                .map_err(|error| SecretError::Backend {
                    account: account.to_owned(),
                    message: error.to_string(),
                })?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(secret.as_bytes());
            }
            let status = child.wait().map_err(|error| SecretError::Backend {
                account: account.to_owned(),
                message: error.to_string(),
            })?;
            if !status.success() {
                return Err(SecretError::Backend {
                    account: account.to_owned(),
                    message: "secret-tool refused to store the secret".to_owned(),
                });
            }
            return Ok(());
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = (account, secret);
            Err(SecretError::Backend {
                account: account.to_owned(),
                message: "OS keychain is not implemented on this platform".to_owned(),
            })
        }
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        #[cfg(target_os = "macos")]
        {
            let _ = Command::new("/usr/bin/security")
                .args(["delete-generic-password", "-s", SERVICE_NAME, "-a", account])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            Ok(())
        }
        #[cfg(target_os = "linux")]
        {
            let _ = Command::new("secret-tool")
                .args(["clear", "service", SERVICE_NAME, "account", account])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            return Ok(());
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = account;
            Ok(())
        }
    }
}

/// One word for the `security` tool, whatever is in it.
#[cfg(target_os = "macos")]
fn quoted(word: &str) -> String {
    format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::quoted;

    #[test]
    fn a_key_cannot_end_its_quotes() {
        assert_eq!(quoted("sk-1"), "\"sk-1\"");
        assert_eq!(quoted(r#"a"b\c"#), r#""a\"b\\c""#);
    }
}
