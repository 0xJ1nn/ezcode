//! Runs the user's hooks. Each is a guest: whatever it does, the turn goes on without it.

mod answer;
mod event;
mod matching;
mod trust;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use ez_core::{Errand, Hearing, HookRunner, Moment, Outcome, Scene, Word, run_guest};
use ez_protocol::{Environment, Guests, Hook, HookGroup, Hooks};
use ez_tools::{Piped, PipedJob};
use tokio::task::JoinSet;

use answer::{Answered, understand};

pub use trust::HookTrust;

/// How long a hook may take when it does not say.
const USUAL_TIME: u64 = 600;
/// How often hooks can keep a turn from ending while the model does nothing in between.
const MAX_IDLE_ROUNDS: u32 = 8;

/// The hooks of one config file, and the folder of the project they are for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookSet {
    /// What the file says.
    pub hooks: Hooks,
    /// The project's folder.
    pub folder: PathBuf,
}

/// Every hook of a session.
pub struct HookCommands {
    /// The user's own, then those of the project once the user has agreed to them.
    pub sets: Vec<HookSet>,
    /// How much of an answer is read.
    pub guests: Guests,
    /// The variables they start with.
    pub env: Environment,
    /// Where an answer goes that is larger.
    pub overflow: PathBuf,
    /// Tells the user something.
    pub tell: Box<dyn Fn(String) + Send + Sync>,
    /// How often the turn has been kept going since the model last did something.
    pub rounds: AtomicU32,
}

/// One hook that is about to run.
struct Run {
    hook: Hook,
    folder: PathBuf,
    cwd: PathBuf,
    env: Environment,
    input: Vec<u8>,
}

impl HookRunner for HookCommands {
    fn run<'a>(&'a self, scene: Scene<'a>, moment: Moment<'a>) -> Hearing<'a> {
        Box::pin(async move {
            match moment {
                Moment::BeforeTool(_) | Moment::Stop { again: false, .. } => self.rounds.store(0, Ordering::Relaxed),
                Moment::SessionStart { .. } | Moment::AfterTool(..) | Moment::Stop { again: true, .. } => {}
            }
            let hooks = self.meant(moment);
            if hooks.is_empty() {
                return Word::default();
            }
            let input = event::json(scene, moment).to_string().into_bytes();
            let mut running = JoinSet::new();
            for (at, (hook, folder)) in hooks.into_iter().enumerate() {
                let run = Run {
                    hook,
                    folder,
                    cwd: scene.cwd.to_path_buf(),
                    env: self.env.clone(),
                    input: input.clone(),
                };
                let errand = Errand {
                    // The time a hook has is its own, whether it says something meanwhile or not.
                    silence: None,
                    size: self.guests.size.and_then(|size| usize::try_from(size).ok()),
                    overflow: self.overflow.clone(),
                };
                let about = event::About::from(moment);
                running.spawn(async move { (at, run.hook.command.clone(), run.answer(errand, about).await) });
            }
            let mut answers = running.join_all().await;
            answers.sort_by_key(|(at, ..)| *at);
            let mut word = Word::default();
            for (_, command, answered) in answers {
                self.take(&mut word, moment, &command, answered);
            }
            self.not_forever(moment, word)
        })
    }
}

impl HookCommands {
    /// The hooks for this moment. The same one in two files runs once.
    fn meant(&self, moment: Moment<'_>) -> Vec<(Hook, PathBuf)> {
        let names = event::names(moment);
        let mut meant: Vec<(Hook, PathBuf)> = Vec::new();
        for set in &self.sets {
            for group in groups(&set.hooks, moment) {
                let fits = matching::fits(&group.matcher, &names).unwrap_or_else(|why| {
                    (self.tell)(why);
                    true
                });
                if !fits {
                    continue;
                }
                for hook in &group.hooks {
                    if !meant.iter().any(|(known, _)| known == hook) {
                        meant.push((hook.clone(), set.folder.clone()));
                    }
                }
            }
        }
        meant
    }

    /// Adds what one hook said to the word of all.
    fn take(&self, word: &mut Word, moment: Moment<'_>, command: &str, answered: Result<Answered, String>) {
        match (answered, moment) {
            (Ok(answered), _) => {
                for line in answered.lines {
                    (self.tell)(line);
                }
                add(&mut word.stop, answered.word.stop);
                add(&mut word.ask, answered.word.ask);
                word.add.extend(answered.word.add);
                word.end |= answered.word.end;
            }
            (Err(why), Moment::BeforeTool(_)) => {
                let why = format!("the hook `{command}` {why}, so the tool did not run");
                add(&mut word.stop, Some(why));
            }
            (Err(why), Moment::SessionStart { .. } | Moment::AfterTool(..) | Moment::Stop { .. }) => {
                (self.tell)(format!("the hook `{command}` {why}"));
            }
        }
    }

    /// Lets a turn end that hooks keep going although nothing happens in it any more.
    fn not_forever(&self, moment: Moment<'_>, word: Word) -> Word {
        let keeps_going = word.stop.is_some() || !word.add.is_empty();
        if !matches!(moment, Moment::Stop { .. }) || !keeps_going {
            return word;
        }
        if self.rounds.fetch_add(1, Ordering::Relaxed) < MAX_IDLE_ROUNDS {
            return word;
        }
        (self.tell)(format!(
            "a hook kept the turn going {MAX_IDLE_ROUNDS} times and nothing was done, so the turn ends here"
        ));
        Word::default()
    }
}

fn add(all: &mut Option<String>, one: Option<String>) {
    let Some(one) = one else {
        return;
    };
    match all {
        Some(all) => {
            all.push('\n');
            all.push_str(&one);
        }
        None => *all = Some(one),
    }
}

fn groups<'h>(hooks: &'h Hooks, moment: Moment<'_>) -> &'h [HookGroup] {
    match moment {
        Moment::SessionStart { .. } => &hooks.session_start,
        Moment::BeforeTool(_) => &hooks.pre_tool_use,
        Moment::AfterTool(..) => &hooks.post_tool_use,
        Moment::Stop { .. } => &hooks.stop,
    }
}

impl Run {
    /// Runs the hook. `Err` says what went wrong, to follow its name.
    async fn answer(self, errand: Errand, about: event::About) -> Result<Answered, String> {
        let limit = Duration::from_secs(self.hook.timeout.unwrap_or(USUAL_TIME));
        let ended = std::sync::Arc::new(std::sync::Mutex::new(None));
        let end = std::sync::Arc::clone(&ended);
        let size = errand.size;
        let work = move |mut answer: ez_core::Answer| async move {
            let running = async {
                let folder = self.folder.display().to_string();
                let job = PipedJob {
                    command: &self.hook.command,
                    args: self.hook.args.as_deref(),
                    cwd: &self.cwd,
                    env: &self.env,
                    also: &[("EZ_PROJECT_DIR", folder.clone()), ("CLAUDE_PROJECT_DIR", folder)],
                };
                let mut piped = Piped::start(job, self.input)?;
                let unread = |error: std::io::Error| format!("gave an answer that cannot be read: {error}");
                while let Some(piece) = piped.next().await.map_err(unread)? {
                    answer.write(&piece).await.map_err(unread)?;
                }
                Ok::<_, String>(piped.ended().await)
            };
            let done = tokio::time::timeout(limit, running).await;
            let done = done.map_err(|_| format!("took longer than {} seconds and was ended", limit.as_secs()))??;
            *end.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(done);
            Ok(())
        };
        match run_guest(errand, work, |said| Ok(said.to_vec())).await {
            Outcome::Ready(said) => {
                let ended = ended.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
                let ended = ended.ok_or("stopped before it answered")?;
                understand(about, &said, &ended)
            }
            Outcome::TooBig { kept, .. } => {
                let _ = tokio::fs::remove_file(kept).await;
                Err(format!("answered with more than {} bytes", size.unwrap_or_default()))
            }
            Outcome::Late { after } => Err(format!("gave no answer in {} seconds", after.as_secs())),
            Outcome::Broken { reason } => Err(reason),
        }
    }
}
