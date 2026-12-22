//! Sends a request to a provider and streams the events of its reply.

use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll};

use ez_protocol::{Event, ModelId};
use futures_core::Stream;
use tokio::sync::mpsc;

use crate::refusal::refusal;
use crate::reply::ReplyDecoder;

/// How many events wait for a slow reader before the provider has to.
const WAITING: usize = 64;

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
    decoder.reply().model = Some(model.clone());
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
    let unread = |error: reqwest::Error| format!("{provider} could not be read: {error}");
    let mut response = match while_read(&sender, request.send()).await {
        None => return,
        Some(Ok(response)) => response,
        Some(Err(error)) => {
            decoder.reply().fail(unread(error), true);
            send_ready(&sender, &mut decoder).await;
            return;
        }
    };
    if let Some(refusal) = refusal(&provider, &key, &mut response).await {
        decoder.reply().fail(refusal.message, refusal.retryable);
        send_ready(&sender, &mut decoder).await;
        return;
    }
    let mut body = std::pin::pin!(response.bytes_stream());
    loop {
        match while_read(&sender, poll_fn(|cx| body.as_mut().poll_next(cx))).await {
            None => return,
            Some(Some(Ok(bytes))) => decoder.push(&bytes),
            Some(Some(Err(error))) => decoder.reply().fail(unread(error), true),
            Some(None) => decoder.finish(),
        }
        if !send_ready(&sender, &mut decoder).await || decoder.reply().finished() {
            return;
        }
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
