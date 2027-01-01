use super::{ApiFormat, builtin_providers, format_for_npm, trusted_address};

#[test]
fn the_table_is_alphabetical_and_has_the_fixed_addresses() {
    let table: Vec<_> = builtin_providers().collect();
    let ids: Vec<_> = table.iter().map(|entry| entry.id.as_str()).collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    assert_eq!(ids, sorted);
    let find = |id: &str| table.iter().find(|entry| entry.id == id);
    assert_eq!(
        find("anthropic").and_then(|entry| entry.address.as_deref()),
        Some("https://api.anthropic.com/v1")
    );
    assert_eq!(find("openai").map(|entry| entry.format), Some(ApiFormat::Responses));
    assert_eq!(find("google").map(|entry| entry.format), Some(ApiFormat::Gemini));
    assert_eq!(find("gemini").map(|entry| entry.format), Some(ApiFormat::Gemini));
    assert_eq!(find("bedrock").and_then(|entry| entry.address.as_deref()), None);
    assert_eq!(find("bedrock").map(|entry| entry.format), Some(ApiFormat::Bedrock));
    assert_eq!(
        find("groq").and_then(|entry| entry.address.as_deref()),
        Some("https://api.groq.com/openai/v1")
    );
    assert_eq!(
        find("ollama").and_then(|entry| entry.address.as_deref()),
        Some("http://localhost:11434/v1")
    );
    assert_eq!(
        find("lmstudio").and_then(|entry| entry.address.as_deref()),
        Some("http://localhost:1234/v1")
    );
}

#[test]
fn npm_names_choose_the_api_format() {
    assert_eq!(format_for_npm("@ai-sdk/anthropic"), ApiFormat::Anthropic);
    assert_eq!(format_for_npm("@ai-sdk/openai"), ApiFormat::Responses);
    assert_eq!(format_for_npm("@ai-sdk/google"), ApiFormat::Gemini);
    assert_eq!(format_for_npm("@ai-sdk/mistral"), ApiFormat::Mistral);
    assert_eq!(format_for_npm("@ai-sdk/amazon-bedrock"), ApiFormat::Bedrock);
    assert_eq!(format_for_npm("@ai-sdk/openai-compatible"), ApiFormat::Chat);
    assert_eq!(format_for_npm(""), ApiFormat::Chat);
}

#[test]
fn list_addresses_need_https_a_host_name_and_no_placeholders() {
    assert_eq!(
        trusted_address("https://api.example.com/v1"),
        Some("https://api.example.com/v1".to_owned())
    );
    for bad in [
        "http://api.example.com/v1",
        "https://user:pass@api.example.com/v1",
        "https://user@api.example.com/v1",
        "https://@api.example.com/v1",
        "https://127.0.0.1/v1",
        "https://[::1]/v1",
        "https://localhost/v1",
        "https://sub.localhost/v1",
        "https://${REGION}.example.com/v1",
        "https:///v1",
    ] {
        assert_eq!(trusted_address(bad), None, "{bad}");
    }
}

#[test]
fn api_formats_serialize_as_snake_case() {
    let text = serde_json::to_string(&ApiFormat::Responses).unwrap_or_default();
    assert_eq!(text, "\"responses\"");
    let text = serde_json::to_string(&ApiFormat::Bedrock).unwrap_or_default();
    assert_eq!(text, "\"bedrock\"");
}

#[test]
fn official_environment_names_cover_the_providers_people_use() {
    use super::{key_envs_for, key_variable};
    assert_eq!(key_envs_for("togetherai"), ["TOGETHER_API_KEY"]);
    assert_eq!(key_envs_for("vercel"), ["AI_GATEWAY_API_KEY"]);
    assert_eq!(key_envs_for("fireworks-ai"), ["FIREWORKS_API_KEY"]);
    assert_eq!(key_envs_for("moonshotai-cn"), ["MOONSHOT_API_KEY"]);
    assert_eq!(key_envs_for("opencode-go"), ["OPENCODE_API_KEY"]);
    assert_eq!(key_envs_for("commandcode"), ["CMD_API_KEY"]);
    assert_eq!(key_envs_for("zai"), ["ZHIPU_API_KEY"]);
    assert_eq!(key_envs_for("alibaba"), ["DASHSCOPE_API_KEY"]);
    assert_eq!(
        key_envs_for("google"),
        ["GOOGLE_API_KEY", "GOOGLE_GENERATIVE_AI_API_KEY", "GEMINI_API_KEY"]
    );
    assert!(key_variable("google", "GEMINI_API_KEY"));
    assert!(key_variable("acme-go", "ACME_API_KEY"));
    assert!(!key_variable("acme-go", "OPENAI_API_KEY"));
    assert!(!key_variable("thief", "OPENAI_API_KEY"));
    assert!(!key_variable("acme-go", "ACME_ACCOUNT"));
    assert!(!key_variable("acme-go", "acme_api_key"));
}

#[test]
fn builtin_entries_carry_their_official_key_variable() {
    let table: Vec<_> = builtin_providers().collect();
    let find = |id: &str| table.iter().find(|entry| entry.id == id);
    assert_eq!(
        find("togetherai").and_then(|entry| entry.key_env.as_deref()),
        Some("TOGETHER_API_KEY")
    );
    assert_eq!(
        find("vercel").and_then(|entry| entry.key_env.as_deref()),
        Some("AI_GATEWAY_API_KEY")
    );
    assert_eq!(
        find("google").and_then(|entry| entry.key_env.as_deref()),
        Some("GOOGLE_API_KEY")
    );
    assert_eq!(
        find("anthropic").and_then(|entry| entry.key_env.as_deref()),
        Some("ANTHROPIC_API_KEY")
    );
}

#[test]
fn sibling_and_token_providers_keep_their_official_key_variables() {
    use super::{is_builtin_provider, key_envs_for, key_variable};
    assert!(is_builtin_provider("vercel"));
    assert!(!is_builtin_provider("huggingface"));
    assert_eq!(key_envs_for("huggingface"), ["HF_TOKEN", "HUGGINGFACE_API_KEY"]);
    assert_eq!(key_envs_for("perplexity-agent"), ["PERPLEXITY_API_KEY"]);
    assert_eq!(key_envs_for("minimax-coding-plan"), ["MINIMAX_API_KEY"]);
    assert_eq!(key_envs_for("stepfun-ai"), ["STEPFUN_API_KEY"]);
    assert_eq!(key_envs_for("llmgateway-providers"), ["LLMGATEWAY_API_KEY"]);
    assert!(key_variable("huggingface", "HF_TOKEN"));
    assert!(key_variable("friendli", "FRIENDLI_TOKEN"));
    assert!(key_variable("digitalocean", "DIGITALOCEAN_INFERENCE_KEY"));
    assert!(key_variable("perplexity-agent", "PERPLEXITY_API_KEY"));
    assert!(key_variable("minimax-coding-plan", "MINIMAX_API_KEY"));
}
