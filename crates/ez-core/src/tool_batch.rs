//! Runs a model's tool calls: read-only batches concurrently, state-changing calls in order.

use std::future::Future;
use std::pin::Pin;
use std::task::Poll;

use ez_models::{ToolCall, UNREADABLE};
use ez_protocol::ToolResult;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::gate::ApprovalGate;
use crate::history::STOPPED;
use crate::loop_guard::{LoopAction, append_note};
use crate::meant_call::unwrap_call;
use crate::permissions::is_built_in;
use crate::plan_mode::PLAN;
use crate::routes::Asked;
use crate::session::Session;
use crate::site_desk::SiteDesk;
use crate::tool_call::Verdict;
use crate::turn::{CallPlace, ToolExecutor, TurnEnd, refused};

/// One preflighted call inside a parallel read-only batch.
enum Prepared {
    /// Already refused or skipped before execution.
    Done {
        call_id: String,
        name: String,
        input: Value,
        result: ToolResult,
    },
    /// Approved to run concurrently with other read-only calls.
    Run {
        call: ToolCall,
        place: CallPlace,
        outside: bool,
        heard: bool,
    },
}

impl Session {
    /// Runs every tool call from one model reply, batching consecutive read-only calls concurrently.
    /// Returns `Some(end)` if the loop guard pauses and stops the turn.
    pub(crate) async fn run_calls<T: ToolExecutor, G: ApprovalGate>(
        &mut self,
        calls: Vec<ToolCall>,
        asked: &Asked<'_>,
        tools: &T,
        gate: &G,
        step: &CancellationToken,
    ) -> Option<TurnEnd> {
        let mut iter = calls.into_iter().peekable();
        while let Some(first) = iter.next() {
            if step.is_cancelled() || self.hooks_end() {
                break;
            }
            if !self.can_batch(&first, tools) {
                if let Some(end) = self.run_one_and_observe(first, asked, tools, gate, step).await {
                    return Some(end);
                }
                continue;
            }
            let mut batch = vec![first];
            while let Some(next) = iter.peek() {
                if !self.can_batch(next, tools) {
                    break;
                }
                if let Some(call) = iter.next() {
                    batch.push(call);
                }
            }
            if batch.len() == 1 {
                if let Some(only) = batch.pop()
                    && let Some(end) = self.run_one_and_observe(only, asked, tools, gate, step).await
                {
                    return Some(end);
                }
                continue;
            }
            if let Some(end) = self.run_parallel_batch(batch, asked, tools, gate, step).await {
                return Some(end);
            }
        }
        None
    }

    /// True when a call can join a concurrent read-only batch without altering session security state.
    fn can_batch<T: ToolExecutor>(&self, call: &ToolCall, tools: &T) -> bool {
        let mut name = call.name.clone();
        let mut input = call.input.clone();
        unwrap_call(&mut name, &mut input);
        if input.get(UNREADABLE).is_some() || name == "web" || name == PLAN {
            return false;
        }
        // Outside tools taint the turn; only batch them once the turn is already tainted so permission rules stay exact.
        if !is_built_in(&name) && !self.heard_outside {
            return false;
        }
        tools.is_parallel_safe(&name, &input)
    }

    /// Runs one serial call, feeds the loop guard, and commits the answer.
    async fn run_one_and_observe<T: ToolExecutor, G: ApprovalGate>(
        &mut self,
        call: ToolCall,
        asked: &Asked<'_>,
        tools: &T,
        gate: &G,
        step: &CancellationToken,
    ) -> Option<TurnEnd> {
        let call_id = call.call_id.clone();
        let mut name = call.name.clone();
        let mut input = call.input.clone();
        unwrap_call(&mut name, &mut input);
        let result = self.run_call(call, asked, tools, gate, step).await;
        self.commit_and_observe(call_id, &name, &input, result, gate, step)
            .await
    }

    /// Runs a batch of read-only calls: sequential preflight, concurrent execution, sequential commit.
    async fn run_parallel_batch<T: ToolExecutor, G: ApprovalGate>(
        &mut self,
        batch: Vec<ToolCall>,
        asked: &Asked<'_>,
        tools: &T,
        gate: &G,
        step: &CancellationToken,
    ) -> Option<TurnEnd> {
        let prepared = self.preflight_batch(batch, asked, gate, step).await;
        let mut futures = Vec::new();
        for item in &prepared {
            if let Prepared::Run { call, place, .. } = item {
                futures.push(Box::pin(tools.execute(&call.name, call.input.clone(), place.clone())));
            }
        }
        let mut ran = join_all(futures).await.into_iter();
        for item in prepared {
            match item {
                Prepared::Done {
                    call_id,
                    name,
                    input,
                    result,
                } => {
                    if let Some(end) = self
                        .commit_and_observe(call_id, &name, &input, result, gate, step)
                        .await
                    {
                        return Some(end);
                    }
                }
                Prepared::Run {
                    call, outside, heard, ..
                } => {
                    let result = ran.next().unwrap_or_else(|| refused(STOPPED.to_owned()));
                    self.heard_outside |= outside;
                    if heard {
                        self.hear_after(&call, &result, step).await;
                    }
                    if let Some(end) = self
                        .commit_and_observe(call.call_id, &call.name, &call.input, result, gate, step)
                        .await
                    {
                        return Some(end);
                    }
                }
            }
        }
        None
    }

    /// Phase 1: runs hooks and permissions sequentially so approval prompts never overlap.
    async fn preflight_batch<G: ApprovalGate>(
        &mut self,
        batch: Vec<ToolCall>,
        asked: &Asked<'_>,
        gate: &G,
        step: &CancellationToken,
    ) -> Vec<Prepared> {
        let mut prepared = Vec::with_capacity(batch.len());
        for mut call in batch {
            if step.is_cancelled() || self.hooks_end() {
                break;
            }
            unwrap_call(&mut call.name, &mut call.input);
            let ask = match self.hear_before(&call, step).await {
                Ok(ask) => ask,
                Err(why) => {
                    prepared.push(Prepared::Done {
                        call_id: call.call_id,
                        name: call.name,
                        input: call.input,
                        result: refused(why),
                    });
                    continue;
                }
            };
            let fenced = match self.decide(&call, ask, asked, gate, step).await {
                Verdict::Run { fenced } => fenced,
                Verdict::Refused(why) => {
                    prepared.push(Prepared::Done {
                        call_id: call.call_id,
                        name: call.name,
                        input: call.input,
                        result: refused(why),
                    });
                    continue;
                }
            };
            if call.name == "read"
                && let Some(path) = call.input.get("path").and_then(Value::as_str)
            {
                self.note_read(path);
            }
            let outside = !is_built_in(&call.name);
            let heard = self.listening.runner.is_some();
            let place = self.place(&step.child_token(), fenced, SiteDesk::closed());
            prepared.push(Prepared::Run {
                call,
                place,
                outside,
                heard,
            });
        }
        prepared
    }

    async fn commit_and_observe<G: ApprovalGate>(
        &mut self,
        call_id: String,
        name: &str,
        input: &Value,
        mut result: ToolResult,
        gate: &G,
        step: &CancellationToken,
    ) -> Option<TurnEnd> {
        match self.loops.observe(name, input, &result) {
            LoopAction::Continue => {
                self.answer(call_id, result);
                None
            }
            LoopAction::Nudge(note) => {
                append_note(&mut result, &note);
                self.answer(call_id, result);
                None
            }
            LoopAction::Pause { tool, repeats } => {
                self.answer(call_id, result);
                self.pause_loop(&tool, repeats, gate, step).await
            }
        }
    }
}

/// Polls a vector of pinned futures concurrently without extra crates, preserving exact index order.
async fn join_all<F: Future + Unpin>(mut futures: Vec<F>) -> Vec<F::Output> {
    if futures.is_empty() {
        return Vec::new();
    }
    let mut results: Vec<Option<F::Output>> = (0..futures.len()).map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut remaining = 0usize;
        for (index, future) in futures.iter_mut().enumerate() {
            if results[index].is_some() {
                continue;
            }
            match Pin::new(future).poll(cx) {
                Poll::Ready(value) => results[index] = Some(value),
                Poll::Pending => remaining += 1,
            }
        }
        if remaining == 0 { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
    results.into_iter().flatten().collect()
}
