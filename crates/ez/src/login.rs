//! `ez login <provider>` and `ez logout <provider>`: subscription sign-in for OpenAI ChatGPT and Google.

use anyhow::{anyhow, bail};
use ez_core::oauth_tokens::{OAuthTokens, delete_oauth_tokens, save_oauth_tokens};
use ez_core::secrets::{KeychainStore, SecretStore};
use ez_models::oauth::{OPENAI_CALLBACK_PORT, OpenAiOAuth, Pkce, is_google_bearer, parse_callback, strip_bearer};
use ez_server::{forget_key, remember_key};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::args::AuthAction;
use crate::errands::opens;
use crate::mcp_sign_in::Browser;
use crate::output::say;

const GOOGLE_KEYS_URL: &str = "https://aistudio.google.com/apikey";
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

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
        "google" | "gemini" => login_google(browser).await,
        other => bail!(
            "sign-in is available for `openai` and `google`, not `{other}`; set an API key in `/models` or env instead"
        ),
    }
}

/// Runs the OpenAI ChatGPT OAuth PKCE browser sign-in flow and saves tokens + `saved-keys` entry.
pub(crate) async fn sign_in_openai_browser(
    browser: Browser,
    allow_stdin: bool,
    on_url: impl FnOnce(&str, bool),
) -> anyhow::Result<()> {
    let client_id = configured_client_id("openai").or_else(|| std::env::var("OPENAI_OAUTH_CLIENT_ID").ok());
    let oauth = OpenAiOAuth::with_client_id(client_id);
    let pkce = Pkce::generate();
    let listener = match TcpListener::bind(("127.0.0.1", OPENAI_CALLBACK_PORT)).await {
        Ok(listener) => listener,
        Err(_) => TcpListener::bind(("127.0.0.1", 0)).await?,
    };
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://localhost:{port}/auth/callback");
    let page = oauth.authorize_url(&redirect_uri, &pkce);
    let opened = if browser == Browser::Open {
        let open_url = page.clone();
        std::thread::spawn(move || opens(&open_url));
        true
    } else {
        false
    };
    on_url(&page, opened);
    let callback = if allow_stdin {
        tokio::select! {
            res = wait_loopback(listener) => res?,
            Some(pasted) = read_line_async() => pasted,
        }
    } else {
        tokio::time::timeout(std::time::Duration::from_secs(300), wait_loopback(listener))
            .await
            .map_err(|_| anyhow!("timed out waiting for ChatGPT browser sign-in"))??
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
    let _ = remember_key("openai");
    Ok(())
}

async fn login_openai(browser: Browser) -> anyhow::Result<()> {
    sign_in_openai_browser(browser, true, |page, opened| {
        let lead = if opened {
            format!("Sign in with ChatGPT in your browser. If it does not open, go to:\n\n{page}\n")
        } else {
            format!("To sign in with ChatGPT, go to:\n\n{page}\n")
        };
        let _ = say(&lead);
        let _ = say(
            "ez waits until you are done. If the browser is on another computer, paste the final redirect URL here and press enter.",
        );
    })
    .await?;
    say("You are signed in to OpenAI with your ChatGPT plan. Open `/models` in ez to pick an OpenAI model.")
}

async fn login_google(browser: Browser) -> anyhow::Result<()> {
    if let Some(client_id) = configured_client_id("google").or_else(|| std::env::var("GOOGLE_OAUTH_CLIENT_ID").ok()) {
        return login_google_oauth(browser, client_id).await;
    }
    match browser {
        Browser::Open => {
            say(&format!(
                "Opening Google AI Studio to get a Gemini key. If your browser does not open, go to:\n\n{GOOGLE_KEYS_URL}\n"
            ))?;
            std::thread::spawn(|| opens(GOOGLE_KEYS_URL));
        }
        Browser::Print => {
            say(&format!("Get a Gemini key at:\n\n{GOOGLE_KEYS_URL}\n"))?;
        }
    }
    say("Paste your Gemini API key (AIza...) or a Google OAuth bearer token (ya29...) and press enter:")?;
    let Some(raw) = read_line_async().await else {
        bail!("no key or token entered");
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("no key or token entered");
    }
    if is_google_bearer(trimmed) {
        let token = strip_bearer(trimmed);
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
        let _ = remember_key("google");
        say("Saved your Google bearer token in your keychain. Open `/models` in ez to pick a Gemini model.")
    } else {
        KeychainStore.set("google", trimmed).map_err(|error| anyhow!(error))?;
        let _ = remember_key("google");
        say("Saved your Google API key in your keychain. Open `/models` in ez to pick a Gemini model.")
    }
}

async fn login_google_oauth(browser: Browser, client_id: String) -> anyhow::Result<()> {
    let oauth = OpenAiOAuth {
        client_id,
        auth_url: GOOGLE_AUTH_URL.to_owned(),
        token_url: GOOGLE_TOKEN_URL.to_owned(),
    };
    let pkce = Pkce::generate();
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/auth/callback");
    let page = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fgenerative-language.retriever&code_challenge={}&code_challenge_method=S256&state={}&access_type=offline&prompt=consent",
        oauth.auth_url,
        oauth.client_id,
        redirect_uri.replace(':', "%3A").replace('/', "%2F"),
        pkce.challenge,
        pkce.state,
    );
    match browser {
        Browser::Open => {
            say(&format!(
                "Sign in with Google in your browser. If it does not open, go to:\n\n{page}\n"
            ))?;
            let open_url = page.clone();
            std::thread::spawn(move || opens(&open_url));
        }
        Browser::Print => say(&format!("To sign in with Google, go to:\n\n{page}\n"))?,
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
    save_oauth_tokens(&KeychainStore, "google", &tokens).map_err(|error| anyhow!(error))?;
    let _ = remember_key("google");
    say("You are signed in to Google. Open `/models` in ez to pick a Gemini model.")
}

fn configured_client_id(provider: &str) -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    let loaded = ez_core::load_config(ez_core::user_config_path().as_deref(), &cwd).ok()?;
    loaded
        .config
        .providers
        .get(provider)
        .and_then(|p| p.oauth_client_id.clone())
        .filter(|id| !id.trim().is_empty())
}

fn logout(provider: &str) -> anyhow::Result<()> {
    let canonical = match provider {
        "openai-responses" => "openai",
        "gemini" => "google",
        other => other,
    };
    delete_oauth_tokens(&KeychainStore, canonical).map_err(|error| anyhow!(error))?;
    if KeychainStore.get(canonical).ok().flatten().is_none() {
        let _ = forget_key(canonical);
    }
    say(&format!(
        "Signed out of {canonical} and cleared saved OAuth tokens from your keychain."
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
