//! Command dispatch for keys, pointer clicks and the command palette.

use ez_core::Setting;
use ez_models::Thinking;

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

    /// Goes on to the next level, and says what the model on screen makes of it.
    pub fn change_effort(&mut self) {
        self.effort = self.effort.next();
        let model = &self.view.model;
        let asked = match self.catalog.limits(model).thinks.ask(self.effort) {
            Thinking::On { level: Some(level), .. } if level != self.effort => {
                Some(format!("{} thinks at {}", model.id, level.name()))
            }
            Thinking::Unsaid if !model.id.is_empty() => Some(format!("{} has no levels to choose", model.id)),
            Thinking::On { .. } | Thinking::Off | Thinking::Unsaid => None,
        };
        self.toast = Some((format!("effort: {}", self.effort.name()), asked, false));
    }

    /// Applies one `CommandId` triggered by keyboard, pointer click, or command palette.
    pub fn run_command(&mut self, cmd: CommandId) {
        self.last_command = Some(cmd);
        self.query.clear();
        self.selected = 0;
        match cmd {
            CommandId::Home => self.screen = Screen::Home,
            CommandId::Sessions => self.screen = Screen::Sessions,
            CommandId::NewSession => self.new_session(),
            CommandId::Rewind => {
                if self.view.is_busy() {
                    let hint = Some("wait for it, or stop it with esc".to_owned());
                    self.toast = Some(("still working".to_owned(), hint, true));
                    return;
                }
                self.screen = Screen::Rewind;
                self.view.rewind_points.clear();
                // The turn before the last: going back to the last one changes nothing.
                self.selected = 1;
                self.tell(SessionAction::ListRewind);
            }
            CommandId::Models => {
                self.screen = Screen::Models;
                self.tab = 0;
            }
            CommandId::Effort => {
                self.change_effort();
                self.push_action(UiAction::Save(vec![Setting::Effort(self.effort)]));
            }
            CommandId::Login => self.screen = Screen::Login,
            CommandId::Usage => self.screen = Screen::Usage,
            CommandId::Context => self.screen = Screen::Context,
            CommandId::ToggleLeft => self.toggle_panel(Side::Left),
            CommandId::ToggleRight => self.toggle_panel(Side::Right),
            CommandId::Loaders => self.screen = Screen::Loaders,
            CommandId::Settings => self.screen = Screen::Settings,
            CommandId::Keys => {
                self.screen = Screen::Keys;
                self.tab = 0;
            }
            CommandId::Setup => {
                self.screen = Screen::Onboarding;
                self.tab = 0;
            }
            CommandId::Doctor => {
                self.screen = Screen::Doctor;
                self.push_action(UiAction::RerunDoctor);
            }
            CommandId::Palette => self.screen = Screen::Palette,
            CommandId::Find => {
                self.find = match self.find {
                    Some(_) => None,
                    None => Some(Find::default()),
                };
                self.screen = Screen::Session;
            }
            CommandId::CycleMode => self.set_mode(modes::next(self.view.mode)),
            CommandId::SetMode(mode) => self.set_mode(mode),
            CommandId::Diff => {
                self.screen = Screen::Diff;
                self.tell(SessionAction::ListChanges);
            }
            CommandId::Commit => {
                let ask = "Commit the changes of this session, with a message that says what changed and why.";
                self.send(ask.to_owned(), Send::by_choice(self.while_working)[0]);
            }
            CommandId::Compact => {
                self.view
                    .transcript
                    .push(TranscriptItem::note("summing up the conversation"));
                self.tell(SessionAction::Compact);
            }
            CommandId::Quit => {
                self.screen = Screen::ExitRecap;
                self.should_quit = true;
            }
        }
    }
}
