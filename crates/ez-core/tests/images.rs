//! Images in messages: what the model gets, and what a saved session keeps.

use std::path::{Path, PathBuf};

use ez_core::history::messages_from_events;
use ez_core::{
    AllowTrustedGate, CallPlace, EventBus, PermissionRules, Session, SessionSetup, SessionStore, ToolExecutor,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Effort, Limits, Message, Provider, Request, ToolSpec};
use ez_protocol::{Event, ImageType, ModelId, ToolResult};
use futures_core::Stream;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// A scripted model that may be known not to read images.
struct Model {
    script: FakeProvider,
    reads_images: Option<bool>,
}

impl Provider for Model {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        self.script.stream(request)
    }

    fn limits(&self) -> Limits {
        Limits {
            reads_images: self.reads_images,
            ..Limits::default()
        }
    }
}

fn model(reads_images: Option<bool>, replies: usize) -> Model {
    let reply = FakeTurn::Text(vec!["ok".to_owned()]);
    Model {
        script: FakeProvider::new(vec![reply; replies]),
        reads_images,
    }
}

struct Tools;

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        ToolResult::Ok { output: json!("") }
    }
}

/// A new folder with one image in it.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ez-images-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    assert!(std::fs::write(dir.join("a.png"), b"\x89PNG").is_ok());
    dir
}

fn open(dir: &Path) -> Session {
    let store = SessionStore::open(dir.join("sessions"));
    Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: dir.to_owned(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules::default(),
        effort: Effort::Medium,
        system_prompt: String::new(),
        bus: EventBus::default(),
        log: store.ok(),
    })
}

async fn say(session: &mut Session, text: &str, model: &Model) {
    session
        .run_turn(text, model, &Tools, &AllowTrustedGate, CancellationToken::new())
        .await;
}

fn is_png(message: &Message) -> bool {
    matches!(message, Message::Image(image) if image.media_type == ImageType::Png && image.data == "iVBORw==")
}

#[tokio::test]
async fn an_image_stays_in_the_saved_session_when_its_file_is_gone() {
    let dir = folder("saved");
    let mut session = open(&dir);
    let model = model(None, 2);
    say(&mut session, "what is in @a.png? and in @missing.png?", &model).await;
    assert!(std::fs::remove_file(dir.join("a.png")).is_ok());
    say(&mut session, "and now?", &model).await;
    for request in model.script.requests() {
        assert!(matches!(&request.messages[0], Message::User { text } if text.contains("@a.png")));
        assert!(is_png(&request.messages[1]));
        assert_eq!(request.messages.iter().filter(|message| is_png(message)).count(), 1);
    }
    let saved = SessionStore::open(dir.join("sessions")).and_then(|store| store.load("s-1"));
    assert_eq!(messages_from_events(&saved.unwrap_or_default()), session.messages);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_model_that_cannot_read_images_is_told_so_and_the_next_one_gets_the_image() {
    let dir = folder("blind");
    let mut session = open(&dir);
    let (blind, seeing) = (model(Some(false), 1), model(Some(true), 1));
    say(&mut session, "look at @a.png", &blind).await;
    say(&mut session, "and you?", &seeing).await;
    let asked = |model: &Model| model.script.requests().remove(0).messages;
    assert!(matches!(&asked(&blind)[1], Message::User { text } if text.contains("cannot read images")));
    assert!(is_png(&asked(&seeing)[1]));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_command_of_the_user_attaches_nothing() {
    let dir = folder("command");
    let mut session = open(&dir);
    session
        .run_command("file @a.png", &Tools, CancellationToken::new())
        .await;
    assert!(!session.messages.iter().any(is_png));
    let _ = std::fs::remove_dir_all(dir);
}
