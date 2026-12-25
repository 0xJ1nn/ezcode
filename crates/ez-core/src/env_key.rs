//! Environment variable names for provider keys, and reading them.

/// Returns the conventional environment variable name for a provider's API key.
pub(crate) fn env_var_for(provider: &str) -> Option<String> {
    let fixed = match provider {
        "anthropic" => Some("ANTHROPIC_API_KEY"),
        "openai" | "openai-responses" => Some("OPENAI_API_KEY"),
        "openrouter" => Some("OPENROUTER_API_KEY"),
        "google" | "gemini" => Some("GEMINI_API_KEY"),
        "deepseek" => Some("DEEPSEEK_API_KEY"),
        "mistral" => Some("MISTRAL_API_KEY"),
        "zhipu" => Some("ZHIPU_API_KEY"),
        "moonshot" => Some("MOONSHOT_API_KEY"),
        "bedrock" => Some("AWS_BEARER_TOKEN_BEDROCK"),
        _ => None,
    };
    if let Some(name) = fixed {
        return Some(name.to_owned());
    }
    if provider.is_empty() {
        return None;
    }
    let mut name: String = provider
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if !name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    name.push_str("_API_KEY");
    Some(name)
}

/// The key in the configured variable, or the provider's variable when none is configured.
pub(crate) fn key_in_env_with<'a>(
    provider: &str,
    key_env: Option<&str>,
    env: impl Fn(&str) -> Option<&'a str>,
) -> Option<String> {
    env(&variable(provider, key_env)?)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
}

/// The variable a provider's key is read from: the configured one, or else the one its name gives.
pub(crate) fn variable(provider: &str, key_env: Option<&str>) -> Option<String> {
    match key_env {
        Some(name) => valid_variable(name).then(|| name.to_owned()),
        None => env_var_for(provider),
    }
}

/// Whether a configured environment variable name can be used.
pub fn valid_variable(name: &str) -> bool {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_') && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::{env_var_for, key_in_env_with};

    #[test]
    fn provider_names_give_usable_variable_names() {
        assert_eq!(env_var_for("opendesign").as_deref(), Some("OPENDESIGN_API_KEY"));
        assert_eq!(env_var_for("my-provider.v2").as_deref(), Some("MY_PROVIDER_V2_API_KEY"));
        assert_eq!(env_var_for("openai-responses").as_deref(), Some("OPENAI_API_KEY"));
        assert_eq!(env_var_for("anthropic").as_deref(), Some("ANTHROPIC_API_KEY"));
        for odd in ["", "---", "1password", "_hidden", "é"] {
            assert_eq!(env_var_for(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_configured_variable_comes_first_and_odd_names_have_no_variable() {
        let env = |name: &str| match name {
            "MY_KEY" => Some("from-config"),
            "OPENDESIGN_API_KEY" => Some("from-provider"),
            _ => None,
        };
        assert_eq!(
            key_in_env_with("opendesign", Some("MY_KEY"), env).as_deref(),
            Some("from-config")
        );
        assert_eq!(
            key_in_env_with("opendesign", None, env).as_deref(),
            Some("from-provider")
        );
        for bad in ["", "1KEY", "MY-KEY", "MY KEY"] {
            assert_eq!(key_in_env_with("opendesign", Some(bad), env), None);
        }
    }
}
