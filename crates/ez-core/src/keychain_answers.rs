//! What the exit codes and messages of the keychain programs mean.

#[cfg(any(target_os = "linux", target_os = "macos", test))]
use crate::secrets::SecretError;

/// Says what to do when the program that talks to the keyring cannot be started.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn no_secret_tool(account: &str, error: &std::io::Error) -> SecretError {
    let message = if error.kind() == std::io::ErrorKind::NotFound {
        let package = "libsecret-tools, or libsecret on Fedora and Arch";
        format!("secret-tool is missing: install {package}{}", or_a_variable(account))
    } else {
        error.to_string()
    };
    SecretError::Backend {
        account: account.to_owned(),
        message,
    }
}

/// What a failed `secret-tool` call means. It ends the same way for an entry that is not there and
/// for a keyring that is not there, and only explains the second.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn no_answer(account: &str, explained: &[u8]) -> Result<Option<String>, SecretError> {
    if explained.trim_ascii().is_empty() {
        Ok(None)
    } else {
        Err(no_keyring(account))
    }
}

/// What a failed store means. A `secret-tool` that fails explains the problem better than a closed pipe.
#[cfg(any(target_os = "linux", all(test, unix)))]
pub(crate) fn store_result(
    account: &str,
    written: Result<(), std::io::Error>,
    output: &std::process::Output,
) -> Result<(), SecretError> {
    if !output.status.success() {
        let explained = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        if ["Error spawning command line", "Cannot autolaunch"]
            .iter()
            .any(|about| explained.contains(about))
        {
            return Err(no_keyring(account));
        }
        let message = if explained.is_empty() {
            no_keyring_message(account)
        } else {
            format!("{}: {explained}", no_keyring_message(account))
        };
        return Err(SecretError::Backend {
            account: account.to_owned(),
            message,
        });
    }
    written.map_err(|error| SecretError::Backend {
        account: account.to_owned(),
        message: error.to_string(),
    })
}

/// The error for a Linux keyring that cannot be reached.
#[cfg(any(target_os = "linux", test))]
fn no_keyring(account: &str) -> SecretError {
    SecretError::Backend {
        account: account.to_owned(),
        message: no_keyring_message(account),
    }
}

/// What a Linux keyring failure says, with the provider's variable when there is one.
#[cfg(any(target_os = "linux", test))]
fn no_keyring_message(account: &str) -> String {
    format!("no keyring is running here{}", or_a_variable(account))
}

/// What a failed `security` command means. Code 44 is errSecItemNotFound, the only reason to say the item is absent.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn absent_or_error(account: &str, code: Option<i32>, stderr: &[u8]) -> Result<(), SecretError> {
    if code == Some(44) {
        return Ok(());
    }
    let message = String::from_utf8_lossy(stderr).trim().to_owned();
    Err(SecretError::Backend {
        account: account.to_owned(),
        message: if message.is_empty() {
            "security could not access the keychain".to_owned()
        } else {
            message
        },
    })
}

/// The way without a keyring, for a provider whose key can come from the environment.
#[cfg(any(target_os = "linux", test))]
fn or_a_variable(account: &str) -> String {
    crate::secrets::KeychainStore::env_var_for(account)
        .map_or_else(String::new, |name| format!("; or set {name} in your shell"))
}

/// One word for the `security` tool, whatever is in it.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn quoted(word: &str) -> String {
    format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use std::io::{Error, ErrorKind};
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    #[cfg(unix)]
    use std::process::{ExitStatus, Output};

    #[cfg(unix)]
    use super::store_result;
    use super::{absent_or_error, no_answer, no_secret_tool, quoted};

    #[cfg(unix)]
    fn output(code: i32, stderr: &str) -> Output {
        Output {
            status: ExitStatus::from_raw(code << 8),
            stdout: Vec::new(),
            stderr: stderr.as_bytes().to_vec(),
        }
    }

    #[test]
    fn a_key_cannot_end_its_quotes() {
        assert_eq!(quoted("sk-1"), "\"sk-1\"");
        assert_eq!(quoted(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(quoted(""), "\"\"");
        assert_eq!(quoted("$KEY; rm -rf /"), "\"$KEY; rm -rf /\"");
    }

    #[test]
    fn only_an_absent_item_is_a_silent_security_failure() {
        assert!(absent_or_error("anthropic", Some(44), b"anything").is_ok());
        let told = absent_or_error(
            "anthropic",
            Some(45),
            b"  security: SecKeychainSearchCopyNext: failed \n",
        )
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
        assert_eq!(
            told,
            "keychain error for anthropic: security: SecKeychainSearchCopyNext: failed"
        );
        let silent = absent_or_error("anthropic", None, b"")
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert_eq!(
            silent,
            "keychain error for anthropic: security could not access the keychain"
        );
    }

    #[test]
    fn a_missing_keyring_program_says_what_to_do() {
        let missing = Error::from(ErrorKind::NotFound);
        let told = no_secret_tool("anthropic", &missing).to_string();
        assert!(
            told.contains("install libsecret-tools") && told.contains("ANTHROPIC_API_KEY"),
            "{told}"
        );
        assert!(no_secret_tool("acme", &missing).to_string().contains("ACME_API_KEY"));
    }

    #[test]
    fn a_missing_keyring_is_not_a_missing_key() {
        assert!(matches!(no_answer("mistral", b""), Ok(None)));
        let told = no_answer(
            "mistral",
            b"secret-tool: Cannot autolaunch D-Bus without X11 $DISPLAY\n",
        );
        let told = told.err().map(|error| error.to_string()).unwrap_or_default();
        assert!(
            told.contains("no keyring is running") && told.contains("MISTRAL_API_KEY"),
            "{told}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_store_that_cannot_start_dbus_is_like_a_missing_keyring() {
        let missing = store_result("ez-test", Ok(()), &output(1, ""))
            .err()
            .map(|error| error.to_string());
        for stderr in [
            "secret-tool: Cannot autolaunch D-Bus without X11 $DISPLAY\n",
            "Error spawning command line “dbus-launch --autolaunch=abc”: Failed to execute child process\n",
        ] {
            let told = store_result("ez-test", Ok(()), &output(1, stderr))
                .err()
                .map(|error| error.to_string());
            assert_eq!(told, missing, "{stderr}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_store_prefers_what_secret_tool_said() {
        let error = store_result("ez-test", Ok(()), &output(1, "  secret-tool: Timeout was reached \n"))
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(error.contains("no keyring is running here"), "{error}");
        assert!(error.contains("Timeout was reached"), "{error}");
        assert!(!error.contains("Broken pipe"), "{error}");

        let error = store_result("ez-test", Err(Error::from(ErrorKind::BrokenPipe)), &output(1, ""))
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(error.contains("no keyring is running here"), "{error}");
        assert!(!error.contains("Broken pipe"), "{error}");

        assert!(store_result("ez-test", Ok(()), &output(0, "")).is_ok());
        let error = store_result("ez-test", Err(Error::from(ErrorKind::BrokenPipe)), &output(0, ""))
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(error.contains("keychain error for ez-test"), "{error}");
    }
}
