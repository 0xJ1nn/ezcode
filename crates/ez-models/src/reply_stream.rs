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

/// How long a reply may take to begin. A local model on a slow computer reads a long prompt for many minutes.
const BEGINNING: Duration = Duration::from_secs(30 * 60);

/// How long a provider may send nothing once its reply has begun.
const SILENCE: Duration = Duration::from_secs(5 * 60);

/// Sends `request` and decodes what comes back, on a task of its own. Dropping the stream ends it.
pub(crate) fn reply_stream<D>(
    provider: &str,
    key: &str,
    model: &ModelId,
    request: reqwest::RequestBuilder,
    mut decoder: D,
) -> impl Stream<Item = Event> + Send + use<D>
where
    D: ReplyDecoder + Send + 'static,
{
    decoder.for_model(model.clone());
    let (sender, receiver) = mpsc::channel(WAITING);
    tokio::spawn(run(provider.to_owned(), key.to_owned(), request, decoder, sender));
    Events { receiver }
}

async fn run<D: ReplyDecoder>(
    provider: String,
    key: String,
    request: reqwest::RequestBuilder,
    mut decoder: D,
    sender: mpsc::Sender<Event>,
) {
    let unread = |error: reqwest::Error| format!("{provider} could not be read: {}", describe(&error));
    let silent = |limit: Duration| format!("{provider} sent nothing for {} minutes", limit.as_secs() / 60);
    let mut limit = BEGINNING;
    let mut until = Instant::now() + limit;
    let mut response = match while_read(&sender, timeout_at(until, request.send())).await {
        None => return,
        Some(Ok(Ok(response))) => response,
        Some(Ok(Err(error))) => {
            decoder.reply().fail(unread(error), true);
            send_ready(&sender, &mut decoder).await;
            return;
        }
        Some(Err(_)) => {
            decoder.reply().fail(silent(limit), true);
            send_ready(&sender, &mut decoder).await;
            return;
        }
    };
    let read_refusal = while_read(&sender, refusal(&provider, &key, &mut response)).await;
    if let Some(refusal) = match read_refusal {
        None => return,
        Some(refusal) => refusal,
    } {
        decoder
            .reply()
            .fail_with(refusal.message, refusal.retryable, refusal.retry_after);
        send_ready(&sender, &mut decoder).await;
        return;
    }
    let mut body = std::pin::pin!(response.bytes_stream());
    loop {
        let next = while_read(&sender, timeout_at(until, poll_fn(|cx| body.as_mut().poll_next(cx)))).await;
        match next {
            None => return,
            Some(Err(_)) => decoder.reply().fail(silent(limit), true),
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
        until = Instant::now() + limit;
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
