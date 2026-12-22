//! Command dispatch for keys, pointer clicks and the command palette.

use ez_core::PermissionMode;

use crate::commands::CommandId;
use crate::store::{AppState, OpenSession, Screen, TranscriptItem, UiAction};

impl AppState {
    /// Applies one `CommandId` triggered by keyboard, pointer click, or command palette.
    pub fn run_command(&mut self, cmd: CommandId) {
        self.last_command = Some(cmd);
        self.query.clear();
        self.selected = 0;
        match cmd {
            CommandId::Home => self.screen = Screen::Home,
            CommandId::Sessions => self.screen = Screen::Sessions,
            CommandId::NewSession => {
                let fresh = self
                    .open_sessions
                    .get(self.current_tab)
                    .is_some_and(|open| open.id.is_empty() && open.title == "new session")
                    && self.transcript.is_empty();
                if !fresh {
                    self.open_sessions.push(OpenSession {
                        id: String::new(),
                        title: "new session".to_owned(),
                    });
                    self.current_tab = self.open_sessions.len().saturating_sub(1);
                }
                self.transcript.clear();
                self.rewind_points.clear();
                self.close_approval();
                self.session_title = "new session".to_owned();
                self.scroll = 0;
                self.screen = Screen::Session;
                self.push_action(UiAction::NewSession);
            }
            CommandId::Rewind => {
                self.screen = Screen::Rewind;
                self.rewind_points.clear();
                // The turn before the last: going back to the last one changes nothing.
                self.selected = 1;
                self.push_action(UiAction::ListRewind);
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
                self.permission_mode = match self.permission_mode {
                    PermissionMode::Ask => PermissionMode::Build,
                    PermissionMode::Build => PermissionMode::Ask,
                };
                self.push_action(UiAction::SetMode(self.permission_mode));
            }
            CommandId::Compact => {
                self.transcript
                    .push(TranscriptItem::note("summing up the conversation"));
                self.push_action(UiAction::Compact);
            }
            CommandId::Quit => {
                self.screen = Screen::ExitRecap;
                self.should_quit = true;
            }
        }
    }
}
