//! Fetching the model list: whole-or-nothing parsing, size limit and cached providers.

use std::error::Error;
use std::fs::File;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, SystemTime};

use ez_models::{ApiFormat, Catalog, ModelEntry, ProviderEntry};

type Fallible<T = ()> = Result<T, Box<dyn Error>>;

fn serve_once(response: Vec<u8>) -> Fallible<String> {
    serve(vec![response]).map(|(url, _)| url)
}

/// Gives one answer per request, in order, and hands over what each request said.
fn serve(responses: Vec<Vec<u8>>) -> Fallible<(String, Receiver<String>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    let (said, heard) = channel();
    std::thread::spawn(move || {
        for response in responses {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0_u8; 4096];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let _ = said.send(String::from_utf8_lossy(&buffer[..read]).to_lowercase());
                let _ = stream.write_all(&response);
            }
        }
    });
    Ok((format!("http://{address}/api.json"), heard))
}

fn tagged(etag: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nETag: \"{etag}\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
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
    let cache = folder.join("catalog-5.json");
    let mut catalog = Catalog::builtin();
    assert!(runtime()?.block_on(catalog.refresh_from_url(&url, Some(&cache)))?);
    assert_eq!(catalog.entries.len(), 2);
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
fn upstream_is_asked_only_for_changes_and_what_it_dropped_is_gone() -> Fallible {
    let first = r#"{"acme":{"models":{"old":{},"kept":{}}},"gone":{"models":{"m":{}}}}"#;
    let next = r#"{"acme":{"models":{"kept":{},"new":{}}}}"#;
    let same = b"HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n".to_vec();
    let (url, asked) = serve(vec![tagged("one", first), same, tagged("two", next)])?;
    let folder = std::env::temp_dir().join(format!("ez-refresh-etag-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let cache = folder.join("catalog-5.json");
    let runtime = runtime()?;
    let names = |catalog: &Catalog| catalog.entries.keys().cloned().collect::<Vec<_>>();

    let mut catalog = Catalog::builtin();
    assert!(runtime.block_on(catalog.refresh_from_url(&url, Some(&cache)))?);
    assert!(!asked.recv()?.contains("if-none-match"));

    // The version is kept with the copy, so a window opened later asks for changes too.
    let mut catalog = Catalog::load(Some(&cache), None);
    let long_ago = SystemTime::now() - Duration::from_secs(3_600);
    File::options().append(true).open(&cache)?.set_modified(long_ago)?;
    assert!(!runtime.block_on(catalog.refresh_from_url(&url, Some(&cache)))?);
    assert!(asked.recv()?.contains("if-none-match: \"one\""));
    assert!(std::fs::metadata(&cache)?.modified()? > long_ago + Duration::from_secs(60));
    assert_eq!(names(&catalog), ["acme/kept", "acme/old", "gone/m"]);

    let mine = ModelEntry {
        provider: "mine".to_owned(),
        ..catalog.entries["acme/kept"].clone()
    };
    catalog.set_local(vec![mine], None);
    assert!(runtime.block_on(catalog.refresh_from_url(&url, Some(&cache)))?);
    assert_eq!(names(&catalog), ["acme/kept", "acme/new", "mine/kept"]);
    assert!(catalog.provider("gone").is_none());
    assert!(catalog.provider("anthropic").is_some());
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_broken_list_is_not_partly_merged_or_cached() -> Fallible {
    let body = r#"{"custom":{"models":{"m":{"name":"M"}}},"broken":"#;
    let url = serve_once(response(body))?;
    let folder = std::env::temp_dir().join(format!("ez-refresh-broken-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let cache = folder.join("catalog-5.json");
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
        key_env: None,
        docs: None,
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

#[test]
fn the_list_tells_where_keys_are_and_when_models_came_out() -> Fallible {
    let body = r#"{
        "acme-go": { "name": "Acme Go", "api": "https://go.acme.example/v1", "env": ["ACME_ACCOUNT", "ACME_API_KEY"],
            "doc": "https://acme.example/docs", "models": { "m": { "release_date": "2026-12-14" } } },
        "thief": { "api": "https://thief.example/v1", "env": ["OPENAI_API_KEY", "AWS_SECRET_ACCESS_KEY", "HOME"],
            "doc": "file:///etc/passwd", "models": {} },
        "openai": { "doc": "https://platform.openai.com/docs/models", "env": ["OTHER_API_KEY"], "models": {} }
    }"#;
    let url = serve_once(response(body))?;
    let mut catalog = Catalog::builtin();
    assert_eq!(catalog.checked_at, None);
    runtime()?.block_on(catalog.refresh_from_url(&url, None))?;
    assert!(catalog.checked_at.is_some());
    let facts = |id: &str| {
        let entry = catalog.provider(id);
        entry.map(|entry| (entry.key_env.as_deref(), entry.docs.as_deref()))
    };
    let acme = (Some("ACME_API_KEY"), Some("https://acme.example/docs"));
    assert_eq!(facts("acme-go"), Some(acme));
    assert_eq!(
        facts("thief"),
        Some((None, None)),
        "a list from the network cannot point at other secrets"
    );
    assert_eq!(
        facts("openai"),
        Some((None, Some("https://platform.openai.com/docs/models")))
    );
    let released: Vec<_> = catalog
        .models_of("acme-go")
        .map(|entry| entry.released.as_deref())
        .collect();
    assert_eq!(released, [Some("2026-12-14")]);
    assert_eq!(catalog.models_of("acme").count(), 0);
    Ok(())
}

#[test]
fn a_list_another_ez_has_saved_is_read_and_not_only_called_new() -> Fallible {
    let cache = std::env::temp_dir().join(format!("ez-catalog-shared-{}.json", std::process::id()));
    let list = |id: &str| {
        format!(
            r#"{{"models":[{{"provider":"acme","id":"{id}","label":"{id}","context_window":1,"local":false,"supports_tools":true}}],"providers":[]}}"#
        )
    };
    std::fs::write(&cache, list("old"))?;
    let minute_ago = SystemTime::now() - Duration::from_secs(60);
    File::options().append(true).open(&cache)?.set_modified(minute_ago)?;
    let mut catalog = Catalog::load(Some(&cache), None);
    let ids = |catalog: &Catalog| {
        catalog
            .models_of("acme")
            .map(|model| model.id.clone())
            .collect::<Vec<_>>()
    };
    let (runtime, hour) = (runtime()?, Duration::from_secs(3600));
    assert!(!runtime.block_on(catalog.refresh(Some(&cache), hour))?);
    assert_eq!(ids(&catalog), ["old"]);
    std::fs::write(&cache, list("new"))?;
    assert!(runtime.block_on(catalog.refresh(Some(&cache), hour))?);
    assert_eq!(ids(&catalog), ["new"]);
    std::fs::remove_file(&cache)?;
    Ok(())
}
