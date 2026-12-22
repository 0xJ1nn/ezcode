//! Command dispatch for keys, pointer clicks and the command palette.

use ez_core::PermissionMode;

use crate::commands::CommandId;
use crate::store::{AppState, Screen, SessionAction, TranscriptItem};

impl AppState {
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
            CommandId::Models => self.screen = Screen::Models,
            CommandId::Login => self.screen = Screen::Login,
            CommandId::Usage => self.screen = Screen::Usage,
            CommandId::Context => self.screen = Screen::Context,
            CommandId::ToggleSidebar => self.show_sidebar = !self.show_sidebar,
            CommandId::Loaders => self.screen = Screen::Loaders,
            CommandId::Settings => self.screen = Screen::Settings,
            CommandId::Keys => {
                self.screen = Screen::Keys;
                self.tab = 0;
            }
            CommandId::Doctor => self.screen = Screen::Doctor,
            CommandId::Palette => self.screen = Screen::Palette,
            CommandId::Find => {
                self.find_open = !self.find_open;
                self.screen = Screen::Session;
            }
            CommandId::CycleMode => {
                self.view.mode = match self.view.mode {
                    PermissionMode::Ask => PermissionMode::Build,
                    PermissionMode::Build => PermissionMode::Ask,
                };
                self.tell(SessionAction::SetMode(self.view.mode));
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
