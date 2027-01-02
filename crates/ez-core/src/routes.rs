//! Other models that do a part of the work: a summary, a check, or the rest of a turn whose model does not answer.

use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::Arc;

use ez_models::{AnyProvider, Limits, Request};
use ez_protocol::{Event, ModelId, ModelName, ModelRoutes};
use futures_core::Stream;
use tokio_util::sync::CancellationToken;

use crate::meant_call::unwrap_call;
use crate::reply::{Reply, StreamEnd};
use crate::session::Session;

/// A model that is being connected, or why it cannot be.
pub type Connecting<'a> = Pin<Box<dyn Future<Output = Result<Arc<dyn AnyProvider>, String>> + Send + 'a>>;

/// Connects a model the user named beside the one of the session.
pub trait ModelSource: Send + Sync {
    /// Finds its address and its key.
    fn connect<'a>(&'a self, model: &'a ModelId) -> Connecting<'a>;
}

/// The other models of a session, and who connects them.
#[derive(Default)]
pub(crate) struct Routes {
    pub(crate) models: ModelRoutes,
    pub(crate) source: Option<Arc<dyn ModelSource>>,
}

/// The part of the work a model of its own can do.
#[derive(Clone, Copy)]
pub(crate) enum Part {
    /// Summing up the conversation, which it has to hold.
    Summary,
    /// Checking one step.
    Check,
}

/// The model that is asked, and its provider.
pub(crate) struct Asked<'a> {
    pub(crate) model: ModelId,
    provider: Way<'a>,
    /// Who goes on when it does not answer, the next one first.
    next: VecDeque<ModelId>,
}

enum Way<'a> {
    Chosen(&'a dyn AnyProvider),
    Other(Arc<dyn AnyProvider>),
}

impl Asked<'_> {
    fn provider(&self) -> &dyn AnyProvider {
        match &self.provider {
            Way::Chosen(provider) => *provider,
            Way::Other(provider) => provider.as_ref(),
        }
    }

    pub(crate) fn stream(&self, request: Request) -> Pin<Box<dyn Stream<Item = Event> + Send + '_>> {
        self.provider().stream_any(request)
    }

    pub(crate) fn limits(&self) -> Limits {
        self.provider().limits_any()
    }

    /// Whether another model can go on when this one does not answer.
    pub(crate) fn has_next(&self) -> bool {
        !self.next.is_empty()
    }
}

impl Session {
    /// Lets other models do parts of the work from the next turn on.
    pub fn set_routes(&mut self, models: ModelRoutes, source: Arc<dyn ModelSource>) {
        self.routes = Routes {
            models,
            source: Some(source),
        };
    }

    /// The model of the session, with those that go on when it does not answer.
    pub(crate) fn chosen<'a>(&self, provider: &'a dyn AnyProvider) -> Asked<'a> {
        let named = self.routes.models.fallback.iter().map(|ModelName(model)| model);
        Asked {
            model: self.model.clone(),
            provider: Way::Chosen(provider),
            next: named.filter(|model| **model != self.model).cloned().collect(),
        }
    }

    /// The model the user named for this part of the work. `None` when `asked` has to do it, which is said when
    /// the named one cannot.
    pub(crate) async fn helper(
        &mut self,
        part: Part,
        asked: &Asked<'_>,
        cancel: &CancellationToken,
    ) -> Option<Asked<'static>> {
        let named = match part {
            Part::Summary => &self.routes.models.summary,
            Part::Check => &self.routes.models.check,
        };
        let ModelName(model) = named.clone().filter(|ModelName(model)| *model != asked.model)?;
        let reached = tokio::select! {
            reached = self.reach(&model) => reached,
            () = cancel.cancelled() => return None,
        };
        let reason = match (reached, part) {
            (Ok(provider), Part::Summary) if self.is_full(provider.limits_any().compact_at) => too_small(&model),
            (Ok(provider), Part::Summary | Part::Check) => {
                return Some(Asked {
                    model,
                    provider: Way::Other(provider),
                    next: VecDeque::new(),
                });
            }
            (Err(why), Part::Summary | Part::Check) => why,
        };
        self.step_in(asked.model.clone(), model, reason);
        None
    }

    /// Has the next model go on when `asked` did not answer. Gives the end back when nobody can.
    pub(crate) async fn go_on(
        &mut self,
        asked: &mut Asked<'_>,
        reply: Reply,
        end: StreamEnd,
        cancel: &CancellationToken,
    ) -> Option<(Reply, StreamEnd)> {
        let StreamEnd::Failed {
            message,
            retryable,
            retry_after_ms,
            cause,
        } = end
        else {
            return Some((reply, end));
        };
        // Half a reply is on the screen already, and a conversation that is too long is not the model's fault.
        let given_up = !reply.is_empty() || ez_models::is_too_long(&message);
        let mut reasons = vec![message];
        while !given_up && let Some(model) = asked.next.pop_front() {
            let reached = tokio::select! {
                reached = self.reach(&model) => reached,
                () = cancel.cancelled() => return Some((reply, StreamEnd::Stopped)),
            };
            match reached {
                Ok(provider) if self.is_full(provider.limits_any().compact_at) => reasons.push(too_small(&model)),
                Ok(provider) => {
                    self.step_in(model.clone(), asked.model.clone(), in_a_row(&reasons));
                    asked.model = model;
                    asked.provider = Way::Other(provider);
                    return None;
                }
                Err(why) => reasons.push(why),
            }
        }
        let end = StreamEnd::Failed {
            message: in_a_row(&reasons),
            retryable,
            retry_after_ms,
            cause,
        };
        Some((reply, end))
    }

    /// Says that `model` does the work of `instead_of`, and why.
    pub(crate) fn step_in(&mut self, model: ModelId, instead_of: ModelId, reason: String) {
        self.emit(Event::ModelSteppedIn {
            session_id: self.id.clone(),
            model,
            instead_of,
            reason,
        });
    }

    /// Publishes an event of a reply, with the model that wrote it when it is another than the session's.
    pub(crate) fn emit_from(&mut self, by: &ModelId, mut event: Event) {
        if let Event::MessageDone { model, .. } = &mut event {
            *model = (*by != self.model).then(|| by.clone());
        }
        if let Event::ToolCall { name, input, .. } = &mut event {
            unwrap_call(name, input);
        }
        self.emit(event);
    }

    async fn reach(&self, model: &ModelId) -> Result<Arc<dyn AnyProvider>, String> {
        match &self.routes.source {
            Some(source) => source.connect(model).await,
            None => Err(format!("{model} cannot be reached here")),
        }
    }
}

/// One line out of several reasons, some of which are sentences.
fn in_a_row(reasons: &[String]) -> String {
    let bare: Vec<&str> = reasons.iter().map(|reason| reason.trim_end_matches('.')).collect();
    bare.join("; ")
}

fn too_small(model: &ModelId) -> String {
    format!("{model} cannot hold a conversation this long")
}
