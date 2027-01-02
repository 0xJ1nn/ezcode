//! Command dispatch for keys, pointer clicks and the command palette.

use ez_protocol::{Effort, PermissionMode, SessionAction, Setting, Thinking, ThinkingStyle, TranscriptMode, UiAction};

use crate::commands::CommandId;
use crate::modes;
use crate::preferences::PREFERENCES;
use crate::store::{AppState, Find, Screen, Send, TranscriptItem};
use crate::styles::ELEMENTS;

impl AppState {
    /// Whether the active session is currently showing expanded verbose tool outputs and thinking.
    pub fn is_verbose(&self) -> bool {
        self.view
            .expand_all
            .unwrap_or(self.transcript == TranscriptMode::Verbose)
    }

    /// Takes what was picked in the slash list: runs a command, or sends the name of a skill as a message.
    pub fn choose(&mut self, name: &str, command: Option<CommandId>) {
        self.clear_input();
        match command {
            Some(command) => self.run_command(command),
            None => {
                self.input_history.push(name.to_owned());
                self.send(name.to_owned(), Send::by_choice(self.while_working)[0]);
            }
        }
    }

    /// Goes on to the next level, and says what the model on screen makes of it. Refuses models with no
    /// effort choices instead of saving an effort they ignore, once the list that says so is here.
    pub fn change_effort(&mut self) -> bool {
        let model = self.view.model.clone();
        let thinks = self
            .catalog
            .closest(&model)
            .map(|entry| entry.thinks.clone())
            .unwrap_or_default();
        if self.catalog.is_listed && thinks.levels.is_empty() && !thinks.budget && !thinks.can_stop {
            let name = if model.id.is_empty() {
                "this model".to_owned()
            } else {
                model.id.clone()
            };
            self.toast = Some((
                "effort not changed".to_owned(),
                Some(format!("{name} has no effort levels")),
                false,
            ));
            return false;
        }
        if thinks.can_stop && thinks.levels.is_empty() && !thinks.budget {
            self.effort = if self.effort == Effort::Off {
                Effort::default()
            } else {
                Effort::Off
            };
        } else {
            self.effort = self.effort.next();
        }
        let asked = match thinks.ask(self.effort) {
            Thinking::On { level: Some(level), .. } if level != self.effort => {
                Some(format!("{} thinks at {}", model.id, level.name()))
            }
            Thinking::On { .. } | Thinking::Off | Thinking::Unsaid => None,
        };
        self.toast = Some((format!("effort: {}", self.effort.name()), asked, false));
        true
    }

    /// Opens the settings, and has the setup below them checked.
    fn open_settings(&mut self) {
        self.open_screen(Screen::Settings);
        self.push_action(UiAction::RerunDoctor);
    }

    /// Applies one `CommandId` triggered by keyboard, pointer click, or command palette.
    pub fn run_command(&mut self, cmd: CommandId) {
        self.last_command = Some(cmd);
        match cmd {
            CommandId::Home => self.open_screen(Screen::Home),
            CommandId::Sessions => self.open_screen(Screen::Sessions),
            CommandId::NewSession => self.new_session(),
            CommandId::Rewind => {
                if self.view.is_busy() {
                    let hint = Some("wait for it, or stop it with esc".to_owned());
                    self.toast = Some(("still working".to_owned(), hint, true));
                    return;
                }
                self.open_screen(Screen::Rewind);
                self.view.rewind_points.clear();
                self.selected = 0;
                self.tell(SessionAction::ListRewind);
            }
            CommandId::Models => self.open_models(),
            CommandId::Effort => {
                if self.change_effort() {
                    self.push_action(UiAction::Save(vec![Setting::Effort(self.effort)]));
                }
            }
            CommandId::Login => {
                self.open_models();
                self.pick_key_of(None);
            }
            CommandId::Usage | CommandId::Context => self.open_screen(Screen::Usage),
            CommandId::Settings => self.open_settings(),
            CommandId::Help => self.open_screen(Screen::Help),
            CommandId::Setup => {
                self.open_setup();
            }
            CommandId::Doctor => {
                self.open_settings();
                self.selected = PREFERENCES.len() + ELEMENTS.len();
                // Drawing brings this back to where the check starts at the top.
                self.page_scroll = usize::MAX;
            }
            CommandId::Find => {
                self.find = match self.find {
                    Some(_) => None,
                    None => Some(Find::default()),
                };
                self.open_screen(Screen::Session);
            }
            CommandId::NextTab => self.next_tab(),
            CommandId::PreviousTab => self.previous_tab(),
            CommandId::CloseTab => self.close_session(),
            CommandId::CycleMode => self.set_mode(modes::next(self.view.mode)),
            CommandId::SetMode(PermissionMode::Plan) => self.plan_again(),
            CommandId::SetMode(mode) => self.set_mode(mode),
            CommandId::Diff => {
                self.open_screen(Screen::Diff);
                self.tell(SessionAction::ListChanges);
            }
            CommandId::Commit => {
                if self.view.files.is_empty() {
                    let hint = Some("no changes in this session".to_owned());
                    self.toast = Some(("nothing to commit".to_owned(), hint, false));
                    return;
                }
                let ask = "Commit the changes of this session, with a message that says what changed and why.";
                self.send(ask.to_owned(), Send::by_choice(self.while_working)[0]);
            }
            CommandId::Compact => {
                self.view
                    .transcript
                    .push(TranscriptItem::note("summing up the conversation"));
                self.tell(SessionAction::Compact);
            }
            CommandId::Verbose => {
                let next = !self.is_verbose();
                self.view.expand_all = Some(next);
                let msg = if next {
                    "expanded tool calls and thinking"
                } else {
                    "collapsed tool calls and thinking"
                };
                let hint = Some("^o to toggle".to_owned());
                self.toast = Some((msg.to_owned(), hint, false));
            }
            CommandId::ThinkingDisplay => {
                self.styles.thinking = match self.styles.thinking {
                    ThinkingStyle::Hidden => ThinkingStyle::Compact,
                    ThinkingStyle::Compact => ThinkingStyle::Fading,
                    ThinkingStyle::Fading => ThinkingStyle::Ticker,
                    ThinkingStyle::Ticker => ThinkingStyle::Framed,
                    ThinkingStyle::Framed => ThinkingStyle::Full,
                    ThinkingStyle::Full => ThinkingStyle::Hidden,
                };
                let label = match self.styles.thinking {
                    ThinkingStyle::Hidden => "hidden",
                    ThinkingStyle::Compact => "collapsed",
                    ThinkingStyle::Fading => "fading",
                    ThinkingStyle::Ticker => "ticker",
                    ThinkingStyle::Framed => "framed",
                    ThinkingStyle::Full => "full (verbose)",
                };
                self.push_action(UiAction::Save(vec![Setting::Styles(self.styles.clone())]));
                self.toast = Some((format!("thinking: {label}"), Some("config.jsonc".to_owned()), false));
            }
            CommandId::TranscriptMode => {
                self.transcript = match self.transcript {
                    TranscriptMode::Compact => TranscriptMode::Detailed,
                    TranscriptMode::Detailed => TranscriptMode::Verbose,
                    TranscriptMode::Verbose => TranscriptMode::Compact,
                };
                self.view.expand_all = None;
                let label = match self.transcript {
                    TranscriptMode::Compact => "compact (tools collapsed)",
                    TranscriptMode::Detailed => "detailed (per-step)",
                    TranscriptMode::Verbose => "verbose (all expanded)",
                };
                self.push_action(UiAction::Save(vec![Setting::Transcript(self.transcript)]));
                self.toast = Some((format!("transcript: {label}"), Some("config.jsonc".to_owned()), false));
            }
            CommandId::Quit => self.ask_to_quit(),
        }
    }
}
