//! `ez login <provider>` and `ez logout <provider>`: subscription sign-in for OpenAI ChatGPT and Google bearer tokens.

use anyhow::{anyhow, bail};
use ez_core::oauth_tokens::{OAuthTokens, delete_oauth_tokens, save_oauth_tokens};
use ez_core::secrets::KeychainStore;
use ez_models::oauth::{OPENAI_CALLBACK_PORT, OpenAiOAuth, Pkce, parse_callback, strip_bearer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::args::AuthAction;
use crate::errands::opens;
use crate::mcp_sign_in::Browser;
use crate::output::say;

/// Executes `ez login` or `ez logout`.
pub(crate) fn auth(action: AuthAction) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        match action {
            AuthAction::Login { provider, browser } => login(&provider, browser).await,
            AuthAction::Logout(provider) => logout(&provider),
        }
    })
}

async fn login(provider: &str, browser: Browser) -> anyhow::Result<()> {
    match provider {
        "openai" | "openai-responses" => login_openai(browser).await,
        "google" | "gemini" => login_google().await,
        other => bail!(
            "subscription sign-in is available for `openai` and `google`, not `{other}`; set an API key in setup or env instead"
        ),
    }
}

async fn login_openai(browser: Browser) -> anyhow::Result<()> {
    let client_id = std::env::var("OPENAI_OAUTH_CLIENT_ID").ok();
    let oauth = OpenAiOAuth::with_client_id(client_id);
    let pkce = Pkce::generate();
    let listener = match TcpListener::bind(("127.0.0.1", OPENAI_CALLBACK_PORT)).await {
        Ok(listener) => listener,
        Err(_) => TcpListener::bind(("127.0.0.1", 0)).await?,
    };
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://localhost:{port}/auth/callback");
    let page = oauth.authorize_url(&redirect_uri, &pkce);
    match browser {
        Browser::Open => say(&format!(
            "Sign in with ChatGPT in your browser. If it does not open, go to:\n\n{page}\n"
        ))?,
        Browser::Print => say(&format!("To sign in with ChatGPT, go to:\n\n{page}\n"))?,
    }
    say(
        "ez waits until you are done. If the browser is on another computer, paste the final redirect URL here and press enter.",
    )?;
    if browser == Browser::Open {
        let open_url = page.clone();
        std::thread::spawn(move || opens(&open_url));
    }
    let callback = tokio::select! {
        res = wait_loopback(listener) => res?,
        Some(pasted) = read_line_async() => pasted,
    };
    let code = parse_callback(&callback, &pkce.state).map_err(|why| anyhow!(why))?;
    let bundle = oauth
        .exchange_code(&code, &redirect_uri, &pkce.verifier)
        .await
        .map_err(|why| anyhow!(why))?;
    let tokens = OAuthTokens {
        access_token: bundle.access_token,
        refresh_token: bundle.refresh_token,
        expires_at: bundle.expires_at,
        account_id: bundle.account_id,
        client_id: Some(bundle.client_id),
    };
    save_oauth_tokens(&KeychainStore, "openai", &tokens).map_err(|error| anyhow!(error))?;
    say("You are signed in to OpenAI with your ChatGPT plan. Tokens are stored in your keychain.")
}

async fn login_google() -> anyhow::Result<()> {
    say(
        "Paste a Google OAuth bearer token (for example from `gcloud auth application-default print-access-token`) and press enter:",
    )?;
    let Some(raw) = read_line_async().await else {
        bail!("no token entered");
    };
    let token = strip_bearer(&raw);
    if token.is_empty() {
        bail!("no token entered");
    }
    let tokens = OAuthTokens {
        access_token: token.to_owned(),
        refresh_token: None,
        expires_at: None,
        account_id: None,
        client_id: None,
    };
    save_oauth_tokens(&KeychainStore, "google", &tokens).map_err(|error| anyhow!(error))?;
    say("Saved your Google bearer token in your keychain.")
}

fn logout(provider: &str) -> anyhow::Result<()> {
    delete_oauth_tokens(&KeychainStore, provider).map_err(|error| anyhow!(error))?;
    say(&format!(
        "Signed out of {provider} and cleared saved OAuth tokens from your keychain."
    ))
}

async fn wait_loopback(listener: TcpListener) -> anyhow::Result<String> {
    let (mut stream, _) = listener.accept().await?;
    let mut buf = [0u8; 4096];
    let read = stream.read(&mut buf).await?;
    let req = String::from_utf8_lossy(&buf[..read]);
    let target = req
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or_default()
        .to_owned();
    let body = "<html><body><p>You are signed in to ezCODE. You can close this page and return to your terminal.</p></body></html>";
    let reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(reply.as_bytes()).await;
    Ok(target)
}

async fn read_line_async() -> Option<String> {
    let (tx, rx) = oneshot::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        while std::io::stdin().read_line(&mut line).is_ok_and(|n| n > 0) {
            if !line.trim().is_empty() {
                let _ = tx.send(line);
                return;
            }
            line.clear();
        }
    });
    rx.await.ok()
}
