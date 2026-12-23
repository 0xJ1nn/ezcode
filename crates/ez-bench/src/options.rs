//! The options of `ez-bench tasks`.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::usage::Price;

pub(crate) const HELP: &str = "\
ez-bench tasks: the same coding tasks for ez, Claude Code, Codex and opencode

  --check               only check the tasks: their tests fail before the solution and pass after it
  --model ID            the model every tool uses
  --upstream URL        the address of its provider, without /v1
  --key-env NAME        the environment variable that holds the API key
  --price IN,CACHED,OUT dollars for a million tokens, to work out the cost
  --out DIR             where the runs and results.jsonl go
  --ez PATH             the ez to test (default: the one in PATH)
  --tools A,B           only these tools: ez, claude, codex, opencode
  --tasks A,B           only these tasks
  --repeat N            how often each tool gets each task (default 1)
  --minutes N           when a run is stopped (default 15)";

#[derive(Debug, Default)]
pub(crate) struct Options {
    pub(crate) check: bool,
    pub(crate) model: String,
    pub(crate) upstream: String,
    pub(crate) key_env: String,
    pub(crate) price: Option<Price>,
    pub(crate) out: PathBuf,
    pub(crate) ez: String,
    pub(crate) tools: Vec<String>,
    pub(crate) tasks: Vec<String>,
    pub(crate) repeat: u32,
    pub(crate) limit: Duration,
}

impl Options {
    pub(crate) fn parse(args: &[String]) -> Result<Self> {
        let mut options = Self {
            ez: "ez".to_owned(),
            repeat: 1,
            limit: Duration::from_secs(15 * 60),
            ..Self::default()
        };
        let mut args = args.iter();
        while let Some(name) = args.next() {
            if name == "--check" {
                options.check = true;
                continue;
            }
            let value = args.next().with_context(|| format!("{name} needs a value"))?;
            let list = || value.split(',').map(str::to_owned).collect();
            match name.as_str() {
                "--model" => options.model.clone_from(value),
                "--upstream" => value.trim_end_matches('/').clone_into(&mut options.upstream),
                "--key-env" => options.key_env.clone_from(value),
                "--price" => options.price = Some(value.parse()?),
                "--out" => options.out = value.into(),
                "--ez" => options.ez.clone_from(value),
                "--tools" => options.tools = list(),
                "--tasks" => options.tasks = list(),
                "--repeat" => options.repeat = value.parse()?,
                "--minutes" => options.limit = Duration::from_secs(value.parse::<u64>()? * 60),
                _ => bail!("unknown option {name}\n\n{HELP}"),
            }
        }
        let needed = [&options.model, &options.upstream, &options.key_env];
        if !options.check && (needed.iter().any(|value| value.is_empty()) || options.out.as_os_str().is_empty()) {
            bail!("--model, --upstream, --key-env and --out are needed\n\n{HELP}");
        }
        Ok(options)
    }

    pub(crate) fn wants(list: &[String], name: &str) -> bool {
        list.is_empty() || list.iter().any(|one| one == name)
    }
}
