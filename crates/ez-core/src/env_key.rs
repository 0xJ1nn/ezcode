//! Environment variable names for provider keys, and reading them.

use ez_models::providers::key_envs_for;

/// Returns the conventional environment variable name for a provider's API key.
pub(crate) fn env_var_for(provider: &str) -> Option<String> {
    env_names(provider).into_iter().next()
}

/// Every environment variable name a provider's key may be in, most standard first.
fn env_names(provider: &str) -> Vec<String> {
    let mut names: Vec<String> = key_envs_for(provider).iter().map(|name| (*name).to_owned()).collect();
    if !matches!(provider, "openai-responses" | "gemini")
        && let Some(derived) = derived_env(provider)
        && !names.contains(&derived)
    {
        names.push(derived);
    }
    names
}

fn derived_env(provider: &str) -> Option<String> {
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

/// The key in the configured variable, or the provider's official variables when none is configured.
pub(crate) fn key_in_env_with<'a>(
    provider: &str,
    key_env: Option<&str>,
    env: impl Fn(&str) -> Option<&'a str>,
) -> Option<String> {
    env_match_with(provider, key_env, env).map(|(_, value)| value)
}

/// The matched variable name and key from the configured variable or the provider's standard variables.
pub(crate) fn env_match_with<'a>(
    provider: &str,
    key_env: Option<&str>,
    env: impl Fn(&str) -> Option<&'a str>,
) -> Option<(String, String)> {
    if let Some(name) = key_env {
        return valid_variable(name)
            .then(|| env(name))
            .flatten()
            .filter(|value| !value.trim().is_empty())
            .map(|value| (name.to_owned(), value.to_owned()));
    }
    env_names(provider).into_iter().find_map(|name| {
        env(&name)
            .filter(|value| !value.trim().is_empty())
            .map(|value| (name, value.to_owned()))
    })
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
    use super::{env_var_for, key_in_env_with, variable};

    #[test]
    fn provider_names_give_usable_variable_names() {
        assert_eq!(env_var_for("opendesign").as_deref(), Some("OPENDESIGN_API_KEY"));
        assert_eq!(env_var_for("my-provider.v2").as_deref(), Some("MY_PROVIDER_V2_API_KEY"));
        assert_eq!(env_var_for("openai-responses").as_deref(), Some("OPENAI_API_KEY"));
        assert_eq!(env_var_for("anthropic").as_deref(), Some("ANTHROPIC_API_KEY"));
        assert_eq!(env_var_for("google").as_deref(), Some("GOOGLE_API_KEY"));
        assert_eq!(env_var_for("togetherai").as_deref(), Some("TOGETHER_API_KEY"));
        for odd in ["", "---", "1password", "_hidden", "é"] {
            assert_eq!(env_var_for(odd), None, "{odd}");
        }
    }

    #[test]
    fn official_variable_names_are_read_for_each_provider() {
        let cases = [
            ("togetherai", "TOGETHER_API_KEY"),
            ("vercel", "AI_GATEWAY_API_KEY"),
            ("fireworks-ai", "FIREWORKS_API_KEY"),
            ("moonshotai", "MOONSHOT_API_KEY"),
            ("moonshotai-cn", "MOONSHOT_API_KEY"),
            ("opencode-go", "OPENCODE_API_KEY"),
            ("commandcode", "CMD_API_KEY"),
            ("zai", "ZHIPU_API_KEY"),
            ("zhipuai", "ZHIPU_API_KEY"),
            ("alibaba", "DASHSCOPE_API_KEY"),
            ("google", "GOOGLE_API_KEY"),
            ("google", "GOOGLE_GENERATIVE_AI_API_KEY"),
            ("google", "GEMINI_API_KEY"),
            ("bedrock", "AWS_BEARER_TOKEN_BEDROCK"),
        ];
        for (provider, name) in cases {
            let env = |key: &str| (key == name).then_some("key-value");
            assert_eq!(
                key_in_env_with(provider, None, env).as_deref(),
                Some("key-value"),
                "{provider} {name}"
            );
        }
    }

    #[test]
    fn a_configured_variable_comes_first_and_odd_names_have_no_variable() {
        let env = |name: &str| match name {
            "TOGETHER_API_KEY" => Some("from-provider"),
            "MY_KEY" => Some("from-config"),
            "OPENDESIGN_API_KEY" => Some("from-derived"),
            _ => None,
        };
        assert_eq!(
            key_in_env_with("togetherai", Some("MY_KEY"), env).as_deref(),
            Some("from-config")
        );
        assert_eq!(
            key_in_env_with("togetherai", None, env).as_deref(),
            Some("from-provider")
        );
        assert_eq!(
            key_in_env_with("opendesign", Some("MY_KEY"), env).as_deref(),
            Some("from-config")
        );
        assert_eq!(
            key_in_env_with("opendesign", None, env).as_deref(),
            Some("from-derived")
        );
        assert_eq!(key_in_env_with("togetherai", Some("UNSET"), env), None);
        assert_eq!(variable("togetherai", Some("MY_KEY")).as_deref(), Some("MY_KEY"));
        for bad in ["", "1KEY", "MY-KEY", "MY KEY"] {
            assert_eq!(key_in_env_with("opendesign", Some(bad), env), None);
            assert_eq!(variable("opendesign", Some(bad)), None);
        }
    }

    #[test]
    fn derived_env_works_as_fallback_and_reports_matched_variable_name() {
        let env = |name: &str| match name {
            "VERCEL_API_KEY" => Some("v-key"),
            "OPENCODE_GO_API_KEY" => Some("go-key"),
            "GEMINI_API_KEY" => Some("g-key"),
            "HF_TOKEN" => Some("hf-key"),
            _ => None,
        };
        assert_eq!(
            super::env_match_with("vercel", None, env),
            Some(("VERCEL_API_KEY".to_owned(), "v-key".to_owned()))
        );
        assert_eq!(
            super::env_match_with("opencode-go", None, env),
            Some(("OPENCODE_GO_API_KEY".to_owned(), "go-key".to_owned()))
        );
        assert_eq!(
            super::env_match_with("google", None, env),
            Some(("GEMINI_API_KEY".to_owned(), "g-key".to_owned()))
        );
        assert_eq!(
            super::env_match_with("huggingface", None, env),
            Some(("HF_TOKEN".to_owned(), "hf-key".to_owned()))
        );
    }
}
