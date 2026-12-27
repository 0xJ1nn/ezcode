//! Sends a request to a provider and streams the events of its reply.

use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use ez_protocol::{Event, ModelId};
use futures_core::Stream;
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout_at};

use crate::http::describe;
use crate::refusal::refusal;
use crate::reply::ReplyDecoder;

/// How many events wait for a slow reader before the provider has to.
const WAITING: usize = 64;

/// How long a hosted reply may take to begin.
const HOSTED_BEGINNING: Duration = Duration::from_secs(10 * 60);
/// How long one hosted reply may run in all.
const HOSTED_TOTAL: Duration = Duration::from_secs(60 * 60);
/// How long a local reply may take to begin: a slow computer reads a long prompt for many minutes.
const LOCAL_BEGINNING: Duration = Duration::from_secs(30 * 60);
/// How long a provider may send nothing once its reply has begun.
const SILENCE: Duration = Duration::from_secs(5 * 60);

/// Providers that are hosted services even when reached through a local forwarder.
const HOSTED_PROVIDERS: [&str; 12] = [
    "openai",
    "openai-responses",
    "anthropic",
    "gemini",
    "google",
    "deepseek",
    "openrouter",
    "mistral",
    "bedrock",
    "groq",
    "xai",
    "zai",
];
/// Providers that run on this computer.
const LOCAL_PROVIDERS: [&str; 7] = [
    "local",
    "ollama",
    "lm-studio",
    "lmstudio",
    "llama.cpp",
    "vllm",
    "koboldcpp",
];

/// How long a reply may take to begin, and how long it may run in all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Patience {
    beginning: Duration,
    total: Option<Duration>,
}

impl Patience {
    /// A hosted service gets ten minutes to begin and an hour in all. A local model gets half an hour to begin and
    /// no total limit, since a slow computer may take as long as it needs without billing by the hour.
    pub(crate) fn for_provider(provider: &str, address: &str) -> Self {
        let hosted = HOSTED_PROVIDERS.contains(&provider)
            || (!LOCAL_PROVIDERS.contains(&provider) && !crate::address::is_here(address));
        if hosted {
            Self {
                beginning: HOSTED_BEGINNING,
                total: Some(HOSTED_TOTAL),
            }
        } else {
            Self {
                beginning: LOCAL_BEGINNING,
                total: None,
            }
        }
    }
}

/// Sends `request` and decodes what comes back, on a task of its own. Dropping the stream ends it.
/// When `fallback` is given, a 400 that names an optional field is tried once more with the plainer request.
pub(crate) fn reply_stream<D>(
    provider: &str,
    key: &str,
    model: &ModelId,
    request: reqwest::RequestBuilder,
    fallback: Option<reqwest::RequestBuilder>,
    address: &str,
    mut decoder: D,
) -> impl Stream<Item = Event> + Send + use<D>
where
    D: ReplyDecoder + Send + 'static,
{
    decoder.for_model(model.clone());
    let (sender, receiver) = mpsc::channel(WAITING);
    let patience = Patience::for_provider(provider, address);
    tokio::spawn(run(
        provider.to_owned(),
        key.to_owned(),
        request.send(),
        fallback,
        patience,
        decoder,
        sender,
    ));
    Events { receiver }
}

/// Whether a refusal names a field the plainer retry leaves out.
fn may_drop_fields(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("http 400")
        && [
            "stream_options",
            "include_usage",
            "reasoning_effort",
            "reasoning",
            "thinking",
            "effort",
            "budget_tokens",
            "$schema",
            "title",
        ]
        .iter()
        .any(|field| lower.contains(field))
}

async fn run<D: ReplyDecoder>(
    provider: String,
    key: String,
    response: impl Future<Output = reqwest::Result<reqwest::Response>>,
    fallback: Option<reqwest::RequestBuilder>,
    patience: Patience,
    mut decoder: D,
    sender: mpsc::Sender<Event>,
) {
    let unread = |error: reqwest::Error| format!("{provider} could not be read: {}", describe(&error));
    let began = Instant::now();
    let total = patience.total.map(|limit| began + limit);
    let soonest = |wait: Duration, from: Instant| match total {
        Some(deadline) => (from + wait).min(deadline),
        None => from + wait,
    };
    let expired = |limit: Duration| -> (String, bool) {
        if total.is_some_and(|deadline| Instant::now() >= deadline) {
            let minutes = patience.total.map(|limit| limit.as_secs() / 60).unwrap_or_default();
            (
                format!("{provider} reply ran longer than {minutes} minutes and was stopped"),
                false,
            )
        } else {
            (
                format!("{provider} sent nothing for {} minutes", limit.as_secs() / 60),
                true,
            )
        }
    };
    let mut fallback = fallback;
    let mut until = soonest(patience.beginning, began);
    let mut response = match while_read(&sender, timeout_at(until, response)).await {
        None => return,
        Some(Ok(Ok(found))) => found,
        Some(Ok(Err(error))) => {
            decoder.reply().fail(unread(error), true);
            send_ready(&sender, &mut decoder).await;
            return;
        }
        Some(Err(_)) => {
            let (message, retryable) = expired(patience.beginning);
            decoder.reply().fail(message, retryable);
            send_ready(&sender, &mut decoder).await;
            return;
        }
    };
    loop {
        let read_refusal = while_read(&sender, refusal(&provider, &key, &mut response)).await;
        let refusal = match read_refusal {
            None => return,
            Some(None) => break,
            Some(Some(refusal)) => refusal,
        };
        if may_drop_fields(&refusal.message)
            && let Some(plain) = fallback.take()
        {
            until = soonest(patience.beginning, Instant::now());
            match while_read(&sender, timeout_at(until, plain.send())).await {
                None => return,
                Some(Ok(Ok(found))) => {
                    response = found;
                    continue;
                }
                Some(Ok(Err(error))) => {
                    decoder.reply().fail(unread(error), true);
                    send_ready(&sender, &mut decoder).await;
                    return;
                }
                Some(Err(_)) => {
                    let (message, retryable) = expired(patience.beginning);
                    decoder.reply().fail(message, retryable);
                    send_ready(&sender, &mut decoder).await;
                    return;
                }
            }
        }
        decoder
            .reply()
            .fail_with(refusal.message, refusal.retryable, refusal.retry_after);
        send_ready(&sender, &mut decoder).await;
        return;
    }
    let mut limit = patience.beginning;
    let mut body = std::pin::pin!(response.bytes_stream());
    loop {
        let next = while_read(&sender, timeout_at(until, poll_fn(|cx| body.as_mut().poll_next(cx)))).await;
        match next {
            None => return,
            Some(Err(_)) => {
                let (message, retryable) = expired(limit);
                decoder.reply().fail(message, retryable);
            }
            Some(Ok(Some(Ok(bytes)))) => {
                limit = SILENCE;
                decoder.push(&bytes);
            }
            Some(Ok(Some(Err(error)))) => decoder.reply().fail(unread(error), true),
            Some(Ok(None)) => decoder.finish(),
        }
        if !send_ready(&sender, &mut decoder).await || decoder.reply().finished() {
            return;
        }
        until = soonest(limit, Instant::now());
    }
}

/// Waits for `work`, or gives up once nobody reads the reply: a stopped turn costs nothing more.
async fn while_read<T>(sender: &mpsc::Sender<Event>, work: impl Future<Output = T>) -> Option<T> {
    let mut work = std::pin::pin!(work);
    let mut unread = std::pin::pin!(sender.closed());
    poll_fn(|cx| match unread.as_mut().poll(cx) {
        Poll::Ready(()) => Poll::Ready(None),
        Poll::Pending => work.as_mut().poll(cx).map(Some),
    })
    .await
}

/// Passes on what is ready. False once nobody reads it.
async fn send_ready<D: ReplyDecoder>(sender: &mpsc::Sender<Event>, decoder: &mut D) -> bool {
    while let Some(event) = decoder.next_event() {
        if sender.send(event).await.is_err() {
            return false;
        }
    }
    true
}

struct Events {
    receiver: mpsc::Receiver<Event>,
}

impl Stream for Events {
    type Item = Event;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Event>> {
        self.get_mut().receiver.poll_recv(cx)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use tokio::time::timeout;

    use super::*;
    use crate::chat_decoder::ChatDecoder;

    #[test]
    fn only_a_400_about_an_optional_field_may_be_retried_plainer() {
        assert!(may_drop_fields(
            "ollama failed or refused the request (HTTP 400): Unrecognized request argument: stream_options"
        ));
        assert!(may_drop_fields(
            "local failed or refused the request (HTTP 400): unknown field reasoning_effort"
        ));
        assert!(!may_drop_fields(
            "deepseek failed or refused the request (HTTP 400): maximum context length is 131072 tokens"
        ));
        assert!(!may_drop_fields(
            "ollama failed or refused the request (HTTP 429): busy"
        ));
    }

    #[test]
    fn hosted_and_local_providers_have_their_own_patience() {
        let hosted = Patience::for_provider("openrouter", "https://openrouter.ai/api/v1");
        assert_eq!(hosted.beginning.as_secs(), 10 * 60);
        assert_eq!(hosted.total, Some(HOSTED_TOTAL));
        let named_local = Patience::for_provider("ollama", "https://tunnel.example/v1");
        assert_eq!(named_local.beginning.as_secs(), 30 * 60);
        assert_eq!(named_local.total, None);
        let local_box = Patience::for_provider("mybox", "http://127.0.0.1:8000/v1");
        assert_eq!(local_box.beginning.as_secs(), 30 * 60);
        assert_eq!(local_box.total, None);
    }

    /// Answers one request with a 401 whose body never comes. `None` when nothing can listen here.
    async fn refused() -> Option<reqwest::Result<reqwest::Response>> {
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let address = listener.local_addr().ok()?;
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut buffer = [0_u8; 4096];
            let _ = stream.read(&mut buffer);
            let _ = stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 100\r\n\r\n");
            let _ = stream.read(&mut buffer);
        });
        let client = crate::http::client().ok()?;
        Some(client.get(format!("http://{address}")).send().await)
    }

    #[test]
    fn reading_a_refusal_stops_after_thirty_seconds() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        let Ok(runtime) = runtime else { return };
        runtime.block_on(async {
            let Some(response) = refused().await else { return };
            // Paused any earlier, the clock could skip past every limit before the headers are here.
            tokio::time::pause();
            let (sender, receiver) = mpsc::channel(WAITING);
            let decoder = ChatDecoder::new("local", "s", "m");
            let response = std::future::ready(response);
            let patience = Patience::for_provider("local", "http://127.0.0.1");
            let provider = "local".to_owned();
            tokio::spawn(run(provider, String::new(), response, None, patience, decoder, sender));
            let mut events = Events { receiver };
            let next = poll_fn(|cx| Pin::new(&mut events).poll_next(cx));
            let event = timeout(Duration::from_secs(60), next).await;
            assert!(
                matches!(
                    &event,
                    Ok(Some(Event::SessionError {
                        message,
                        retryable: false,
                        ..
                    })) if message == "the local key was refused (HTTP 401); check the key"
                ),
                "{event:?}"
            );
        });
    }
}
