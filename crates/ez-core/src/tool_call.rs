//! One tool call: decide, ask or check, run, and keep what it changed.

use std::path::{Path, PathBuf};

use ez_models::{Provider, ToolCall, UNREADABLE};
use ez_protocol::{ApprovalReply, MemberState, Question, ToolResult};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::checkpoint::normal_key;
use crate::gate::ApprovalGate;
use crate::history::STOPPED;
use crate::permissions::{CallCheck, Decision, check_permission, check_site, is_built_in, real_path_of};
use crate::session::Session;
use crate::site_desk::SiteDesk;
use crate::turn::{ToolExecutor, refused};

/// What became of a call before it ran.
enum Verdict {
    /// It runs, in the sandbox or outside it.
    Run {
        /// Whether it is inside.
        fenced: bool,
    },
    /// It does not run, and the model reads why.
    Refused(String),
}

impl Session {
    pub(crate) async fn run_tool<P: Provider, T: ToolExecutor, G: ApprovalGate>(
        &mut self,
        call: ToolCall,
        provider: &P,
        tools: &T,
        gate: &G,
        cancel: &CancellationToken,
    ) -> ToolResult {
        if call.input.get(UNREADABLE).is_some() {
            return refused(format!(
                "the arguments for {} are not a JSON object; send the call again",
                call.name
            ));
        }
        let fenced = match self.decide(&call, provider, gate, cancel).await {
            Verdict::Run { fenced } => fenced,
            Verdict::Refused(why) => return refused(why),
        };
        let (tracked, edit) = if matches!(call.name.as_str(), "edit" | "write") {
            let (checkpoints, neighbours) = (self.checkpoints.clone(), self.neighbours.clone());
            let (cwd, input) = (self.cwd.clone(), call.input.clone());
            let before = tokio::task::spawn_blocking(move || {
                let tracked = tracked_file(&cwd, &input)?;
                let path = normal_key(&tracked);
                checkpoints.record_before(&path);
                Some((tracked, neighbours.edit(&path)))
            });
            before.await.ok().flatten().unzip()
        } else {
            (None, None)
        };
        let name = call.name;
        let command_run = if name == "shell" {
            self.begin_command(cancel).await
        } else {
            None
        };
        if cancel.is_cancelled() {
            return refused(STOPPED.to_owned());
        }
        let command = call.input.get("command").and_then(Value::as_str).unwrap_or_default();
        let command = command.to_owned();
        let (desk, mut requests) = SiteDesk::open();
        let mut running = Box::pin(tools.execute(&name, call.input, self.place(cancel, fenced, desk)));
        let result = loop {
            tokio::select! {
                result = &mut running => break result,
                Some(request) = requests.recv() => {
                    let allowed = self.decide_site(&request.site, &command, provider, gate, cancel).await;
                    let _ = request.answer.send(allowed);
                }
            }
        };
        drop(running);
        let _ = tokio::task::spawn_blocking(move || drop(edit)).await;
        self.note_changes(command_run).await;
        self.heard_outside |= name == "web" || !is_built_in(&name);
        if let Some(path) = &tracked {
            self.checkpoints.record_after_async(path.clone()).await;
            self.emit_files().await;
        }
        result
    }

    /// Goes through the rules, and through whoever the mode leaves the rest to.
    async fn decide<P: Provider, G: ApprovalGate>(
        &mut self,
        call: &ToolCall,
        provider: &P,
        gate: &G,
        cancel: &CancellationToken,
    ) -> Verdict {
        loop {
            let rules = self.controls.rules();
            let check = CallCheck {
                name: &call.name,
                input: &call.input,
                cwd: &self.cwd,
                untrusted: self.heard_outside,
                sandbox: rules.sandbox && ez_sandbox::is_available(),
            };
            let decision = check_permission(&rules, check);
            if let Some(verdict) = self.settle(decision, provider, gate, cancel).await {
                return verdict;
            }
        }
    }

    /// The same for a site a command in the sandbox wants to reach.
    async fn decide_site<P: Provider, G: ApprovalGate>(
        &mut self,
        site: &str,
        command: &str,
        provider: &P,
        gate: &G,
        cancel: &CancellationToken,
    ) -> bool {
        loop {
            let decision = check_site(&self.controls.rules(), site, command, self.heard_outside);
            if let Some(verdict) = self.settle(decision, provider, gate, cancel).await {
                return matches!(verdict, Verdict::Run { .. });
            }
        }
    }

    /// Gets the answer a decision still needs. `None` when the mode changed instead, so it has to be made again.
    async fn settle<P: Provider, G: ApprovalGate>(
        &mut self,
        decision: Decision,
        provider: &P,
        gate: &G,
        cancel: &CancellationToken,
    ) -> Option<Verdict> {
        match decision {
            Decision::Allow => Some(Verdict::Run { fenced: false }),
            Decision::Fenced => Some(Verdict::Run { fenced: true }),
            Decision::Deny { reason } => Some(Verdict::Refused(reason)),
            Decision::Check(question) => Some(match self.check(&question, provider, cancel).await {
                Ok(()) => Verdict::Run { fenced: false },
                Err(why) => Verdict::Refused(why),
            }),
            Decision::Ask(question) if self.controls.always_allows(&question) => Some(Verdict::Run { fenced: false }),
            Decision::Ask(question) => self.ask_user(&question, gate, cancel).await,
        }
    }

    /// Asks the user. `None` when the mode changed instead of an answer.
    async fn ask_user<G: ApprovalGate>(
        &mut self,
        question: &Question,
        gate: &G,
        cancel: &CancellationToken,
    ) -> Option<Verdict> {
        let asks = gate.asks_user();
        if asks {
            self.emit_status(MemberState::NeedsYou);
        }
        let reply = tokio::select! {
            biased;
            () = cancel.cancelled() => return Some(Verdict::Refused(STOPPED.to_owned())),
            reply = gate.approve(question) => reply,
        };
        if asks {
            self.emit_status(MemberState::Tool);
        }
        Some(match reply {
            ApprovalReply::Recheck => return None,
            ApprovalReply::AllowOnce => Verdict::Run { fenced: false },
            ApprovalReply::AllowAlways if !question.untrusted => {
                self.controls.always_allow(question);
                Verdict::Run { fenced: false }
            }
            ApprovalReply::AllowAlways | ApprovalReply::Deny => Verdict::Refused(gate.denial(&question.target)),
            ApprovalReply::Reply(text) => Verdict::Refused(format!("not run; the user said: {text}")),
        })
    }
}

fn tracked_file(cwd: &Path, input: &Value) -> Option<PathBuf> {
    let rel = input.get("path").and_then(Value::as_str)?;
    let root = cwd.canonicalize().ok()?;
    // Without `..`, which could lead out again behind a folder that does not exist.
    let resolved = normal_key(&real_path_of(cwd, rel)?);
    resolved.starts_with(&root).then_some(resolved)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::tracked_file;

    #[test]
    fn a_path_that_leads_out_behind_a_missing_folder_is_not_tracked() {
        let cwd = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(tracked_file(cwd, &json!({ "path": "missing/new.txt" })).is_some());
        assert_eq!(tracked_file(cwd, &json!({ "path": "missing/../../Cargo.toml" })), None);
    }
}
