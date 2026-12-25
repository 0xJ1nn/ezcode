//! Command dispatch for keys, pointer clicks and the command palette.

use ez_core::Setting;
use ez_models::{Effort, Thinking};

use crate::commands::CommandId;
use crate::layout::{Side, SizeTier};
use crate::modes;
use crate::store::{AppState, Find, Screen, Send, SessionAction, TranscriptItem, UiAction};

impl AppState {
    fn toggle_panel(&mut self, side: Side) {
        let width = self.viewport_width;
        let tier = SizeTier::resolve(width, self.layout_mode);
        let on = self.panels.toggle(side, width, tier);
        let setting = match side {
            Side::Left => Setting::LeftPanel(on),
            Side::Right => Setting::RightPanel(on),
        };
        self.push_action(UiAction::Save(vec![setting]));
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
    /// effort choices instead of saving an effort they ignore.
    pub fn change_effort(&mut self) -> bool {
        let model = self.view.model.clone();
        let thinks = self.catalog.limits(&model).thinks;
        if thinks.levels.is_empty() && !thinks.budget && !thinks.can_stop {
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
        if thinks.levels.is_empty() && !thinks.budget {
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

    /// Applies one `CommandId` triggered by keyboard, pointer click, or command palette.
    pub fn run_command(&mut self, cmd: CommandId) {
        self.last_command = Some(cmd);
        self.query.clear();
        self.selected = 0;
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
            CommandId::Models => {
                self.open_screen(Screen::Models);
                self.tab = 0;
                self.look_for_keys();
            }
            CommandId::Effort => {
                if self.change_effort() {
                    self.push_action(UiAction::Save(vec![Setting::Effort(self.effort)]));
                }
            }
            CommandId::Login => {
                self.open_screen(Screen::Login);
                self.look_for_keys();
            }
            CommandId::Usage => self.open_screen(Screen::Usage),
            CommandId::Context => self.open_screen(Screen::Context),
            CommandId::ToggleLeft => self.toggle_panel(Side::Left),
            CommandId::ToggleRight => self.toggle_panel(Side::Right),
            CommandId::Loaders => self.open_screen(Screen::Loaders),
            CommandId::Settings => self.open_screen(Screen::Settings),
            CommandId::Keys => {
                self.open_screen(Screen::Keys);
                self.tab = 0;
            }
            CommandId::Setup => {
                self.open_setup();
            }
            CommandId::Doctor => {
                self.open_screen(Screen::Doctor);
                self.push_action(UiAction::RerunDoctor);
            }
            CommandId::Palette => self.open_screen(Screen::Palette),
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
            CommandId::Quit => self.ask_to_quit(),
        }
    }
}
