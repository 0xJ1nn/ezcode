//! The language servers of a session, and the sandbox they run in.

use std::sync::Arc;

use ez_core::{CodeChecks, Session};
use ez_lsp::{LanguageServers, Launch, Setup};
use ez_protocol::{Config, Environment};

use crate::tools_adapter::fence;

/// The language servers that check the code of this session, when the user has turned them on. `tell` reaches the
/// user, now and while they run.
pub fn language_servers(
    cfg: &Config,
    session: &Session,
    env: Environment,
    tell: impl Fn(String) + Send + Sync + 'static,
) -> Option<Arc<dyn CodeChecks>> {
    let (controls, folder) = (session.controls(), session.cwd.clone());
    let wrap = move |launch: Launch| {
        // Asked at each start, since the user can turn the sandbox off and change what is closed.
        let rules = controls.rules();
        if !rules.sandbox || !ez_sandbox::is_available() {
            return launch;
        }
        let fenced = fence(&folder, &rules, Vec::new()).wrap_server(&launch.program, &launch.args);
        fenced.map_or(launch.clone(), |fenced| Launch {
            program: fenced.program,
            args: fenced.args,
            env: launch.env.into_iter().chain(fenced.env).collect(),
        })
    };
    let servers = LanguageServers::new(Setup {
        lsp: cfg.lsp.clone(),
        guests: cfg.guests,
        folder: session.cwd.clone(),
        env,
        wrap: Box::new(wrap),
        tell: Box::new(tell),
    })?;
    Some(Arc::new(servers))
}
