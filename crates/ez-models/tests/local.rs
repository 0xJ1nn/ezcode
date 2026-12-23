//! Which models Ollama and LM Studio have, asked from stand-ins for both.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;

use ez_models::{Catalog, ModelEntry, installed_models};
use ez_protocol::ModelId;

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

/// Only what the server of `provider` lists, so another one on this computer does not matter.
fn listed(provider: &str, address: &str) -> Fallible<Vec<ModelEntry>> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let mut all = runtime.block_on(installed_models(Some((provider, address))));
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
    let cache = folder.join("catalog-2.json");
    // An older version of ez kept models of LM Studio here that nobody had installed.
    let mut stale = listed("lmstudio", &serve(lm_studio)?)?;
    stale.truncate(1);
    std::fs::write(&cache, serde_json::to_string(&stale)?)?;

    let mut catalog = Catalog::load(Some(&cache), None);
    assert_eq!(catalog.local_models().count(), 0);
    assert_eq!(catalog.sets()[2].primary, None);

    let others = catalog.entries.len();
    let installed = listed("ollama", &serve(ollama)?)?;
    assert!(catalog.set_local(installed.clone(), Some(&cache)));
    assert!(!catalog.set_local(installed, Some(&cache)), "nothing changed");
    let next = Catalog::load(Some(&cache), None);
    assert_eq!(next.entries, catalog.entries);
    // The one that can use tools and runs here.
    let local = ModelId {
        provider: "ollama".to_owned(),
        id: "qwen3:8b".to_owned(),
    };
    assert_eq!(next.sets()[2].primary, Some(local));

    assert!(catalog.set_local(Vec::new(), Some(&cache)));
    assert_eq!(catalog.entries.len(), others);
    assert_eq!(Catalog::load(Some(&cache), None).local_models().count(), 0);

    // On the first start there is no folder for it yet.
    std::fs::remove_dir_all(&folder)?;
    assert!(catalog.set_local(stale, Some(&cache)));
    assert_eq!(Catalog::load(Some(&cache), None).local_models().count(), 1);
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}
