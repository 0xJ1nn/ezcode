//! Signing in to an MCP server, staying signed in and signing out, against a server in this test.

mod stand_in;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use ez_core::secrets::{MemoryStore, SecretStore};
use ez_ext::{
    ConnectError, ConnectionLimits, Ended, Ground, ServerEntry, ServerStatus, Servers, SignInError, SignIns, Source,
    Trust,
};
use ez_protocol::{Environment, Guests, McpServer, McpSignIn, ToolResult};
use serde_json::json;
use stand_in::{Fallible, StandIn, fields, visit};
use tokio_util::sync::CancellationToken;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

/// One user: a folder, and a keychain that several windows can open.
struct User {
    folder: PathBuf,
    keys: Arc<MemoryStore>,
}

impl User {
    fn new() -> Self {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ez-sign-in-{}-{id}", std::process::id()));
        Self {
            folder,
            keys: Arc::default(),
        }
    }

    fn window(&self) -> Fallible<Ground> {
        Ok(Ground {
            trust: Trust::open(self.folder.join("allowed.json"))?,
            sign_ins: SignIns::new(self.folder.clone(), self.keys.clone()),
            limits: ConnectionLimits {
                start: Some(Duration::from_secs(20)),
                ..(&Guests::default()).into()
            },
            env: Environment::current(),
            folder: self.folder.clone(),
            logs: self.folder.join("logs"),
        })
    }

    fn first_key(&self, server: &StandIn) -> Fallible<Option<String>> {
        Ok(self.keys.get(&format!("mcp {}", server.address()))?)
    }
}

impl Drop for User {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn entry(server: &StandIn) -> ServerEntry {
    ServerEntry {
        name: "docs".to_owned(),
        source: Source::User,
        config: McpServer {
            url: Some(server.address()),
            ..McpServer::default()
        },
    }
}

/// Signs in with a browser that comes back with `answer`. Gives what the browser then shows.
async fn come_back(window: &Ground, entry: &ServerEntry, answer: &str) -> Fallible<(Result<(), SignInError>, String)> {
    let sign_in = window.sign_in(entry).await?;
    let asked = fields(sign_in.page());
    let back = format!("{}?{answer}&state={}", asked["redirect_uri"], asked["state"]);
    let (done, shown) = tokio::join!(sign_in.finish(std::future::pending()), visit(&back));
    Ok((done, shown?))
}

async fn signed_in(window: &Ground, server: &StandIn) -> Fallible {
    let (done, shown) = come_back(window, &entry(server), "code=the-code").await?;
    done?;
    assert!(shown.contains("You are signed in."), "{shown}");
    Ok(())
}

#[tokio::test]
async fn a_sign_in_opens_the_server_in_every_window_and_the_key_stays_in_the_keychain() -> Fallible {
    let (server, user) = (StandIn::new().await?, User::new());
    let window = user.window()?;
    let refused = window.look(&entry(&server)).await;
    assert!(matches!(refused, Err(ConnectError::NeedsSignIn)), "{refused:?}");

    signed_in(&window, &server).await?;
    {
        let book = server.book();
        let form = &book.asked_for_keys[0];
        assert_eq!(form["resource"], server.address());
        assert!(form.contains_key("code_verifier"), "{form:?}");
    }
    assert_eq!(window.look(&entry(&server)).await?.tools.len(), 1);
    assert_eq!(user.window()?.look(&entry(&server)).await?.tools.len(), 1);

    assert!(user.first_key(&server)?.is_some_and(|key| key.contains("renew-1")));
    for file in std::fs::read_dir(&user.folder)? {
        let path = file?.path();
        if path.is_file() {
            let text = std::fs::read_to_string(&path)?;
            assert!(!text.contains("key-1") && !text.contains("renew-1"), "{path:?}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_key_that_ran_out_is_renewed_also_after_another_window_did_it() -> Fallible {
    let (server, user) = (StandIn::new().await?, User::new());
    signed_in(&user.window()?, &server).await?;
    let open = Servers::open(vec![entry(&server)], &user.window()?);
    open.ready().await;
    assert_eq!(open.states()[0].state, ServerStatus::Ready { tools: 1 });

    server.book().run_out = true;
    assert_eq!(user.window()?.look(&entry(&server)).await?.tools.len(), 1);
    assert!(user.first_key(&server)?.is_some_and(|key| key.contains("renew-2")));

    // The open session still has the first key, and what renewed that one has been used.
    let said = open
        .tools()
        .run("docs__greet", json!({}), CancellationToken::new())
        .await;
    assert!(
        matches!(&said, Some(ToolResult::Ok { output }) if output.to_string().contains("hello")),
        "{said:?}"
    );
    assert_eq!(server.book().key, 3);
    Ok(())
}

#[tokio::test]
async fn a_key_that_cannot_be_renewed_is_deleted_and_the_user_hears_it() -> Fallible {
    let (server, user) = (StandIn::new().await?, User::new());
    signed_in(&user.window()?, &server).await?;
    server.book().run_out = true;
    server.book().renews_none = true;
    let refused = user.window()?.look(&entry(&server)).await;
    assert!(matches!(refused, Err(ConnectError::NeedsSignIn)), "{refused:?}");
    assert_eq!(user.first_key(&server)?, None);
    Ok(())
}

#[tokio::test]
async fn a_no_in_the_browser_keeps_nothing_and_an_answer_to_another_question_is_ignored() -> Fallible {
    let (server, user) = (StandIn::new().await?, User::new());
    let window = user.window()?;
    let (done, shown) = come_back(&window, &entry(&server), "error=access_denied").await?;
    assert!(
        matches!(&done, Err(SignInError::Refused(why)) if why == "access_denied"),
        "{done:?}"
    );
    assert!(shown.contains("You are not signed in"), "{shown}");
    assert_eq!(user.first_key(&server)?, None);

    let sign_in = window.sign_in(&entry(&server)).await?;
    let asked = fields(sign_in.page());
    let back = asked["redirect_uri"].clone();
    let other = async {
        let shown = visit(&format!("{back}?code=the-code&state=guessed")).await?;
        assert!(shown.starts_with("HTTP/1.1 404"), "{shown}");
        visit(&format!("{back}?code=the-code&state={}", asked["state"])).await
    };
    let (done, _) = tokio::join!(sign_in.finish(std::future::pending()), other);
    Ok(done?)
}

#[tokio::test]
async fn the_address_can_be_pasted_when_the_browser_is_elsewhere() -> Fallible {
    let (server, user) = (StandIn::new().await?, User::new());
    let window = user.window()?;
    let sign_in = window.sign_in(&entry(&server)).await?;
    let wrong = sign_in.finish(async { Some("yes\n".to_owned()) }).await;
    assert!(matches!(wrong, Err(SignInError::WrongAddress)), "{wrong:?}");

    let sign_in = window.sign_in(&entry(&server)).await?;
    let asked = fields(sign_in.page());
    let ended_at = format!("{}?code=the-code&state={}\n", asked["redirect_uri"], asked["state"]);
    sign_in.finish(async { Some(ended_at) }).await?;
    assert_eq!(window.look(&entry(&server)).await?.tools.len(), 1);
    Ok(())
}

#[tokio::test]
async fn an_open_session_follows_a_sign_in_and_a_sign_out() -> Fallible {
    let (server, user) = (StandIn::new().await?, User::new());
    let open = Servers::open(vec![entry(&server)], &user.window()?);
    open.ready().await;
    assert_eq!(open.states()[0].state, ServerStatus::NeedsSignIn);

    let other = user.window()?;
    signed_in(&other, &server).await?;
    open.look_again();
    open.ready().await;
    assert_eq!(open.states()[0].state, ServerStatus::Ready { tools: 1 });

    assert_eq!(other.sign_out(&entry(&server)).await?, Ended::Told);
    assert_eq!(server.book().ended, ["renew-1"]);
    assert_eq!(user.first_key(&server)?, None);
    open.look_again();
    open.ready().await;
    assert_eq!(open.states()[0].state, ServerStatus::NeedsSignIn);
    let again = other.sign_out(&entry(&server)).await;
    assert!(matches!(again, Err(SignInError::NotSignedIn)), "{again:?}");
    Ok(())
}

#[tokio::test]
async fn a_key_goes_only_to_the_address_it_was_given_for() -> Fallible {
    let (server, other, user) = (StandIn::new().await?, StandIn::new().await?, User::new());
    let window = user.window()?;
    signed_in(&window, &server).await?;
    let refused = window.look(&entry(&other)).await;
    assert!(matches!(refused, Err(ConnectError::NeedsSignIn)), "{refused:?}");
    assert!(other.book().shown.is_empty(), "{:?}", other.book().shown);
    Ok(())
}

#[tokio::test]
async fn a_key_set_by_hand_goes_first_and_is_named_when_it_is_refused() -> Fallible {
    let (server, user) = (StandIn::new().await?, User::new());
    let mut by_hand = entry(&server);
    let key = ("Authorization".to_owned(), "Bearer wrong".to_owned());
    by_hand.config.headers.extend([key]);
    let refused = user.window()?.look(&by_hand).await;
    assert!(matches!(refused, Err(ConnectError::KeyRefused)), "{refused:?}");
    let sign_in = user.window()?.sign_in(&by_hand).await;
    assert!(matches!(sign_in, Err(SignInError::OwnKey)));
    Ok(())
}

#[tokio::test]
async fn a_server_that_registers_nobody_needs_the_name_its_owner_gave_out() -> Fallible {
    let (server, user) = (StandIn::new().await?, User::new());
    server.book().registers_none = true;
    let window = user.window()?;
    let sign_in = window.sign_in(&entry(&server)).await;
    assert!(matches!(sign_in, Err(SignInError::Unregistered)));

    let mut known = entry(&server);
    known.config.oauth = McpSignIn {
        client_id: Some("ours".to_owned()),
        client_secret: Some("shared".to_owned()),
        scopes: vec!["write".to_owned()],
        ..McpSignIn::default()
    };
    let page = window.sign_in(&known).await?.page().to_owned();
    let asked = fields(&page);
    assert_eq!(
        (asked["client_id"].as_str(), asked["scope"].as_str()),
        ("ours", "write")
    );
    assert!(!page.contains("shared"), "{page}");
    let (done, _) = come_back(&window, &known, "code=the-code").await?;
    done?;
    server.book().run_out = true;
    assert_eq!(user.window()?.look(&known).await?.tools.len(), 1);
    Ok(())
}
