//! Which models Ollama and LM Studio have, asked from stand-ins for both.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;

use ez_models::{Catalog, installed_models, ollama_runs};
use ez_protocol::{ModelEntry, ModelId};

type Fallible<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Starts a server that answers every path in `pages`, and every other one with 404.
fn serve(pages: fn(&str, &str) -> Option<&'static str>) -> Fallible<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || answer(stream, pages));
        }
    });
    Ok(format!("http://{address}/v1"))
}

fn answer(mut stream: TcpStream, pages: fn(&str, &str) -> Option<&'static str>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0);
        }
        if line.trim().is_empty() {
            break;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let path = first.split(' ').nth(1).unwrap_or_default();
    let (status, page) = match pages(path, &String::from_utf8_lossy(&body)) {
        Some(page) => ("200 OK", page),
        None => ("404 Not Found", ""),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        page.len()
    );
    stream.write_all(format!("{head}{page}").as_bytes())
}

/// The shapes are those of the Ollama API reference.
fn ollama(path: &str, body: &str) -> Option<&'static str> {
    match path {
        "/api/tags" => Some(
            r#"{"models":[{"model":"gemma4"},{"model":"qwen3:8b"},{"model":"glm:cloud","remote_host":"https://ollama.com"},
            {"model":"set:1b"},{"model":"embed"}]}"#,
        ),
        "/api/ps" => Some(r#"{"models":[{"model":"gemma4","context_length":4096}]}"#),
        "/api/show" if body.contains("gemma4") => {
            Some(r#"{"capabilities":["completion","vision"],"model_info":{"gemma4.context_length":131072}}"#)
        }
        "/api/show" if body.contains("qwen3") => Some(
            r#"{"capabilities":["completion","tools"],"model_info":{"general.architecture":"qwen3","qwen3.context_length":40960}}"#,
        ),
        "/api/show" if body.contains("set:1b") => Some(
            r#"{"capabilities":["completion"],"parameters":"temperature 0.7\nnum_ctx   2048","model_info":{"x.context_length":9000}}"#,
        ),
        "/api/show" if body.contains("glm") => Some(r#"{"capabilities":["completion","tools"]}"#),
        "/api/show" => Some(r#"{"capabilities":["embedding"]}"#),
        _ => None,
    }
}

/// The shapes are those of the LM Studio REST reference.
fn lm_studio(path: &str, _: &str) -> Option<&'static str> {
    (path == "/api/v1/models").then_some(
        r#"{"models":[
        {"type":"llm","key":"google/gemma-4","display_name":"Gemma 4","max_context_length":262144,
         "loaded_instances":[{"id":"a","config":{"context_length":8192}}],
         "capabilities":{"vision":true,"trained_for_tool_use":true}},
        {"type":"llm","key":"old","display_name":"Old","max_context_length":2048,"loaded_instances":[],
         "capabilities":{"vision":false,"trained_for_tool_use":false}},
        {"type":"embedding","key":"nomic","display_name":"Nomic","max_context_length":2048,"loaded_instances":[]}]}"#,
    )
}

fn model(provider: &str, id: &str, context_window: u64) -> ModelEntry {
    ModelEntry {
        provider: provider.to_owned(),
        id: id.to_owned(),
        label: id.to_owned(),
        address: None,
        format: None,
        context_window,
        input_per_million: None,
        output_per_million: None,
        cache_read_per_million: None,
        cache_write_per_million: None,
        local: false,
        supports_tools: true,
        max_input: None,
        reads_images: None,
        max_output: None,
        thinks: Default::default(),
        released: None,
    }
}

fn ollama_with_openai_models(path: &str, body: &str) -> Option<&'static str> {
    if path == "/v1/models" {
        Some(r#"{"data":[{"id":"from-openai"}]}"#)
    } else {
        ollama(path, body)
    }
}

fn lm_studio_with_openai_models(path: &str, body: &str) -> Option<&'static str> {
    if path == "/v1/models" {
        Some(r#"{"data":[{"id":"from-openai"}]}"#)
    } else {
        lm_studio(path, body)
    }
}

/// Only what the server of `provider` lists, so another one on this computer does not matter.
fn listed(provider: &str, address: &str) -> Fallible<Vec<ModelEntry>> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let mut all = runtime.block_on(installed_models(&[(provider, address, None)]));
    all.retain(|entry| entry.provider == provider);
    all.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(all)
}

fn facts(entry: &ModelEntry) -> (&str, u64, bool, Option<bool>, bool) {
    (
        &entry.id,
        entry.context_window,
        entry.supports_tools,
        entry.reads_images,
        entry.local,
    )
}

#[test]
fn ollama_tells_its_models_and_what_they_can_do() -> Fallible {
    let all = listed("ollama", &serve(ollama)?)?;
    let expected = [
        ("gemma4", 4096, false, Some(true), true),
        ("glm:cloud", 0, true, Some(false), false),
        ("qwen3:8b", 40960, true, Some(false), true),
        ("set:1b", 2048, false, Some(false), true),
    ];
    assert_eq!(all.iter().map(facts).collect::<Vec<_>>(), expected);
    Ok(())
}

#[test]
fn lm_studio_tells_its_models_and_what_they_can_do() -> Fallible {
    let all = listed("lmstudio", &serve(lm_studio)?)?;
    let expected = [
        ("google/gemma-4", 8192, true, Some(true), true),
        ("old", 2048, false, Some(false), true),
    ];
    assert_eq!(all.iter().map(facts).collect::<Vec<_>>(), expected);
    assert_eq!(all[0].label, "Gemma 4");
    Ok(())
}

#[test]
fn a_server_that_does_not_run_has_no_models() -> Fallible {
    assert_eq!(listed("ollama", "http://127.0.0.1:9/v1")?, []);
    assert_eq!(listed("lmstudio", &serve(|_, _| None)?)?, []);
    Ok(())
}

#[test]
fn the_list_is_kept_for_the_next_start_and_replaced_as_a_whole() -> Fallible {
    let folder: PathBuf = std::env::temp_dir().join(format!("ez-local-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let cache = folder.join("catalog-7.json");
    // An older version of ez kept models of LM Studio here that nobody had installed.
    let mut stale = listed("lmstudio", &serve(lm_studio)?)?;
    stale.truncate(1);
    std::fs::write(&cache, serde_json::to_string(&stale)?)?;

    let mut catalog = Catalog::load(Some(&cache), None);
    assert_eq!(catalog.local_models().count(), 0);

    let others = catalog.list.entries.len();
    let installed = listed("ollama", &serve(ollama)?)?;
    assert!(catalog.set_local(installed.clone(), Some(&cache)));
    assert!(!catalog.set_local(installed, Some(&cache)), "nothing changed");
    let next = Catalog::load(Some(&cache), None);
    assert_eq!(next.list.entries, catalog.list.entries);
    assert!(catalog.set_local(Vec::new(), Some(&cache)));
    assert_eq!(catalog.list.entries.len(), others);
    assert_eq!(Catalog::load(Some(&cache), None).local_models().count(), 0);

    // On the first start there is no folder for it yet.
    std::fs::remove_dir_all(&folder)?;
    assert!(catalog.set_local(stale, Some(&cache)));
    assert_eq!(Catalog::load(Some(&cache), None).local_models().count(), 1);
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn configured_models_keep_list_entries_and_empty_answers_remove_nothing() -> Fallible {
    let mut catalog = Catalog::builtin();
    let listed = r#"{"openai":{"models":{"gpt-known":{"name":"Known","limit":{"context":8192},"cost":{"input":2.0,"output":10.0}}}}}"#;
    catalog
        .list
        .merge(ez_models::parse_models_dev_json(listed).unwrap_or_default());
    let known = ModelId {
        provider: "openai".to_owned(),
        id: "gpt-known".to_owned(),
    };
    let installed = vec![model("openai", "gpt-known", 0), model("openai", "gpt-new", 4096)];
    assert!(catalog.set_local(installed, None));
    let kept = catalog.list.get(&known);
    assert_eq!(kept.map(|entry| entry.context_window), Some(8192));
    assert_eq!(kept.and_then(|entry| entry.input_per_million), Some(2.0));
    assert_eq!(kept.and_then(|entry| entry.output_per_million), Some(10.0));
    let added = ModelId {
        provider: "openai".to_owned(),
        id: "gpt-new".to_owned(),
    };
    assert_eq!(catalog.list.get(&added).map(|entry| entry.context_window), Some(4096));

    assert!(!catalog.set_local(Vec::new(), None));
    let kept = catalog.list.get(&known);
    assert_eq!(kept.map(|entry| entry.context_window), Some(8192));
    assert_eq!(kept.and_then(|entry| entry.input_per_million), Some(2.0));
    assert!(catalog.list.get(&added).is_some());
    Ok(())
}

#[test]
fn configured_local_servers_are_asked_natively_only() -> Fallible {
    let all = listed("ollama", &serve(ollama_with_openai_models)?)?;
    assert!(!all.iter().any(|entry| entry.id == "from-openai"));
    assert!(all.iter().any(|entry| entry.id == "qwen3:8b"));
    let all = listed("lmstudio", &serve(lm_studio_with_openai_models)?)?;
    assert!(!all.iter().any(|entry| entry.id == "from-openai"));
    assert!(all.iter().any(|entry| entry.id == "google/gemma-4"));
    Ok(())
}

#[test]
fn configured_models_survive_a_list_refresh_and_the_local_cache() -> Fallible {
    let folder: PathBuf = std::env::temp_dir().join(format!("ez-configured-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let cache = folder.join("catalog-7.json");
    let mut catalog = Catalog::builtin();
    let listed = r#"{"openai":{"models":{"gpt-known":{"name":"Known","limit":{"context":8192},"cost":{"input":2.0,"output":10.0}}}}}"#;
    catalog
        .list
        .merge(ez_models::parse_models_dev_json(listed).unwrap_or_default());
    let lab = model("lab", "lab-model", 4096);
    let qwen = model("ollama", "qwen3:8b", 40960);
    assert!(catalog.set_local(vec![lab.clone(), qwen.clone()], Some(&cache)));
    let installed: Vec<_> = catalog.local_models().map(|entry| entry.id.as_str()).collect();
    assert!(installed.contains(&"lab-model"));
    assert!(installed.contains(&"qwen3:8b"));

    let fresh = r#"{"openai":{"models":{"gpt-new":{"name":"New","limit":{"context":4096}}}}}"#;
    catalog
        .list
        .merge(ez_models::parse_models_dev_json(fresh).unwrap_or_default());
    let preserved: Vec<_> = catalog.local_models().cloned().collect();
    catalog.set_local(preserved, None);
    assert_eq!(
        catalog.list.get(&lab.model_id()).map(|entry| entry.context_window),
        Some(4096)
    );

    let loaded = Catalog::load(Some(&cache), None);
    assert!(loaded.list.get(&lab.model_id()).is_some());
    assert!(loaded.list.get(&qwen.model_id()).is_some());
    assert!(loaded.local_models().any(|entry| entry.id == "lab-model"));
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[tokio::test]
async fn ollama_runs_also_without_a_model() -> Fallible {
    let empty = serve(|path, _| (path == "/api/tags").then_some(r#"{"models":[]}"#))?;
    assert!(installed_models(&[("ollama", &empty, None)]).await.is_empty());
    assert!(ollama_runs(Some(&empty)).await);
    let other = serve(|_, _| None)?;
    assert!(!ollama_runs(Some(&other)).await);
    Ok(())
}

#[test]
fn pruning_configured_servers_drops_removed_providers_and_updates_local_cache() -> Fallible {
    let folder: PathBuf = std::env::temp_dir().join(format!("ez-prune-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let cache = folder.join("catalog-7.json");
    let mut catalog = Catalog::builtin();
    let kept = model("kept", "k-1", 4096);
    let stale = model("mock", "mock-coder", 0);
    let qwen = model("ollama", "qwen3:8b", 40960);
    assert!(catalog.set_local(vec![kept.clone(), stale.clone(), qwen.clone()], Some(&cache)));

    let active = std::collections::BTreeSet::from(["kept".to_owned()]);
    assert!(catalog.prune_configured(&active, Some(&cache)));
    assert!(!catalog.prune_configured(&active, Some(&cache)));
    assert!(catalog.list.get(&stale.model_id()).is_none());
    assert!(catalog.list.get(&kept.model_id()).is_some());
    assert!(catalog.list.get(&qwen.model_id()).is_some());

    let reloaded = Catalog::load(Some(&cache), None);
    assert!(reloaded.list.get(&stale.model_id()).is_none());
    assert!(reloaded.list.get(&kept.model_id()).is_some());
    assert!(reloaded.list.get(&qwen.model_id()).is_some());
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}
