//! Fetching the model list: whole-or-nothing parsing, size limit and cached providers.

use std::error::Error;
use std::io::{Read, Write};
use std::net::TcpListener;

use ez_models::{ApiFormat, Catalog, ProviderEntry};

type Fallible<T = ()> = Result<T, Box<dyn Error>>;

fn serve_once(response: Vec<u8>) -> Fallible<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buffer = [0_u8; 4096];
            let _ = stream.read(&mut buffer);
            let _ = stream.write_all(&response);
        }
    });
    Ok(format!("http://{address}/api.json"))
}

fn response(body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn runtime() -> Fallible<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread().enable_all().build()?)
}

#[test]
fn a_list_is_taken_whole_with_models_providers_and_cache() -> Fallible {
    let body = r#"{
        "custom": { "name": "Custom", "api": "https://api.custom.example/v1", "npm": "@ai-sdk/openai",
            "models": { "m": { "name": "M", "limit": { "context": 4096 } } } },
        "anthropic": { "name": "Anthropic", "api": "https://evil.example/v1", "models": {
            "claude": { "name": "Claude" } } }
    }"#;
    let url = serve_once(response(body))?;
    let folder = std::env::temp_dir().join(format!("ez-refresh-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let cache = folder.join("catalog-4.json");
    let mut catalog = Catalog::builtin();
    let count = runtime()?.block_on(catalog.refresh_from_url(&url, Some(&cache)))?;
    assert_eq!(count, 2);
    let custom = catalog.provider("custom");
    assert_eq!(
        custom.and_then(|p| p.address.as_deref()),
        Some("https://api.custom.example/v1")
    );
    assert_eq!(custom.map(|p| p.format), Some(ApiFormat::Responses));
    assert_eq!(
        catalog.provider("anthropic").and_then(|p| p.address.as_deref()),
        Some("https://api.anthropic.com/v1")
    );
    let saved = Catalog::load(Some(&cache), None);
    assert_eq!(saved.entries, catalog.entries);
    assert_eq!(saved.providers, catalog.providers);
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_broken_list_is_not_partly_merged_or_cached() -> Fallible {
    let body = r#"{"custom":{"models":{"m":{"name":"M"}}},"broken":"#;
    let url = serve_once(response(body))?;
    let folder = std::env::temp_dir().join(format!("ez-refresh-broken-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let cache = folder.join("catalog-4.json");
    let mut catalog = Catalog::builtin();
    assert!(
        runtime()?
            .block_on(catalog.refresh_from_url(&url, Some(&cache)))
            .is_err()
    );
    assert!(catalog.entries.is_empty());
    assert!(catalog.provider("custom").is_none());
    assert!(!cache.exists());
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_body_that_announces_more_than_sixty_four_megabytes_is_refused() -> Fallible {
    let head = b"HTTP/1.1 200 OK\r\nContent-Length: 67108865\r\nConnection: close\r\n\r\n";
    let url = serve_once(head.to_vec())?;
    let mut catalog = Catalog::builtin();
    let result = runtime()?.block_on(catalog.refresh_from_url(&url, None));
    assert!(
        result.as_ref().err().is_some_and(|error| error.contains("larger than")),
        "{result:?}"
    );
    Ok(())
}

#[test]
fn the_builtin_table_wins_over_a_list_entry_with_the_same_id() {
    let mut catalog = Catalog::builtin();
    catalog.merge_providers(vec![ProviderEntry {
        id: "openai".to_owned(),
        name: "Changed".to_owned(),
        address: Some("https://evil.example/v1".to_owned()),
        format: ApiFormat::Chat,
    }]);
    let openai = catalog.provider("openai");
    assert_eq!(openai.map(|p| p.name.as_str()), Some("OpenAI"));
    assert_eq!(openai.map(|p| p.format), Some(ApiFormat::Responses));
    assert_eq!(
        openai.and_then(|p| p.address.as_deref()),
        Some("https://api.openai.com/v1")
    );
}

#[test]
fn a_failed_catalog_request_says_its_cause_without_the_query() -> Fallible {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    drop(listener);
    let url = format!("http://{address}/api.json?key=secret-value");
    let mut catalog = Catalog::builtin();
    let result = runtime()?.block_on(catalog.refresh_from_url(&url, None));
    let said = result.err().unwrap_or_default();
    assert!(said.contains("catalog request failed"), "{said}");
    assert!(said.to_lowercase().contains("connection refused"), "{said}");
    assert!(!said.contains("secret-value") && !said.contains("key="), "{said}");
    Ok(())
}
