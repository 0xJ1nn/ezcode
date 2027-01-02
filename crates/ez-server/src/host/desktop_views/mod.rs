//! Live crew, look-pack, and widget loaders and mutations backed by `ez-crew`, `ez-looks`, and `ez-widgets`.

mod chats;
mod crew;
mod looks;
mod widgets;

use std::path::{Path, PathBuf};

use ez_protocol::{CrewAsk, CrewNews, LooksAsk, SessionAction, UiUpdate, WidgetsAsk, new_session_id};

use crate::host::{Host, WindowId};

impl Host {
    /// Handles crew list, member save, group chat, meeting, and action-session requests via `ez-crew`.
    pub(super) fn crew(&mut self, window: WindowId, folder: PathBuf, ask: CrewAsk) {
        if let CrewAsk::StartActionSession {
            meeting_id,
            action_index,
        } = ask
        {
            self.start_meeting_action(window, &folder, &meeting_id, action_index);
            return;
        }
        let Some(open) = self.windows.get(&window) else {
            return;
        };
        let updates = open.updates.clone();
        let broadcast = self.all_updates();
        let active_work = self.sessions.values().any(|slot| slot.works);
        let is_mutation = !matches!(ask, CrewAsk::List);
        tokio::task::spawn_blocking(move || {
            let user_dir = user_config_subdir("crew");
            let news = crew::handle_crew(user_dir.as_deref(), &folder, active_work, ask);
            if is_mutation {
                for target in broadcast {
                    let _ = target.send(UiUpdate::Crew(folder.clone(), news.clone()));
                }
            } else {
                let _ = updates.send(UiUpdate::Crew(folder, news));
            }
        });
    }

    /// Starts a real coding session from a recorded meeting action item.
    fn start_meeting_action(&mut self, window: WindowId, folder: &Path, meeting_id: &str, action_index: usize) {
        let Some((owner, task)) = crew::find_meeting_action(folder, meeting_id, action_index) else {
            self.toast(window, "Meeting action item not found", None, true);
            return;
        };
        let session_id = new_session_id();
        if let Some(open) = self.windows.get_mut(&window) {
            open.folders.insert(session_id.clone(), folder.to_path_buf());
        }
        let prompt = format!("Assigned to @{owner} from meeting {meeting_id}: {task}");
        self.tell(window, &session_id, SessionAction::Prompt(prompt));
        let news = CrewNews::ActionSessionStarted {
            session_id,
            meeting_id: meeting_id.to_owned(),
            owner,
            task,
        };
        self.send(window, UiUpdate::Crew(folder.to_path_buf(), news));
    }

    /// Loads or registers look packs for `folder` using `ez-looks` and replies with `UiUpdate::Looks`.
    pub(super) fn looks(&self, window: WindowId, folder: PathBuf, ask: LooksAsk) {
        let Some(open) = self.windows.get(&window) else {
            return;
        };
        let updates = open.updates.clone();
        let active_work = self.sessions.values().any(|slot| slot.works);
        tokio::task::spawn_blocking(move || {
            let user_packs = user_config_subdir("packs");
            let user_crew = user_config_subdir("crew");
            match ask {
                LooksAsk::List => {
                    let news = looks::load_looks_news(user_packs.as_deref(), &folder);
                    let _ = updates.send(UiUpdate::Looks(folder, news));
                }
                LooksAsk::SetCustomLook {
                    slug,
                    title,
                    file_path,
                    member_slug,
                } => {
                    let resolved = looks::set_custom_look(
                        user_packs.as_deref(),
                        user_crew.as_deref(),
                        &folder,
                        &slug,
                        &title,
                        &file_path,
                        member_slug.as_deref(),
                    );
                    let _ = updates.send(UiUpdate::Looks(folder.clone(), resolved));
                    let list = looks::load_looks_news(user_packs.as_deref(), &folder);
                    let _ = updates.send(UiUpdate::Looks(folder.clone(), list));
                    if member_slug.is_some() {
                        let crew_news = crew::load_crew_news(user_crew.as_deref(), &folder, active_work);
                        let _ = updates.send(UiUpdate::Crew(folder, crew_news));
                    }
                }
            }
        });
    }

    /// Loads widget manifests for `folder` using `ez-widgets`, runs selection, and replies with `UiUpdate::Widgets`.
    pub(super) fn widgets(&self, window: WindowId, folder: PathBuf, ask: WidgetsAsk) {
        let Some(open) = self.windows.get(&window) else {
            return;
        };
        let updates = open.updates.clone();
        tokio::task::spawn_blocking(move || {
            let user_dir = user_config_subdir("widgets");
            let news = widgets::load_widgets_news(user_dir.as_deref(), &folder, &ask);
            let _ = updates.send(UiUpdate::Widgets(folder, news));
        });
    }
}

pub(super) fn user_config_subdir(name: &str) -> Option<PathBuf> {
    ez_core::user_config_path()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .map(|dir| dir.join(name))
}
