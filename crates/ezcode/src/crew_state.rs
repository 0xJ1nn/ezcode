//! `Window` navigation, section shortcuts, live crew mutation dispatch, and sample scene loaders.

use ez_protocol::{
    CrewAsk, CrewChatRow, CrewMeetingRow, CrewMemberDraft, CrewMemberRow, CrewNews, CrewPlace, CrewRoleRow,
    CrewScheduleRow, HooksAsk, LooksAsk, McpAsk, SkillsAsk, UiAction,
};
use rune::{KeyEvent, Tx};

use crate::crew_view::{ChatsSub, CrewPromptAsk, CrewSub, ExtSub, MemberDraftForm, Section};
use crate::window::Window;

impl Window {
    /// Switches the active rail section and fetches live data for it from `ez-server`.
    pub(crate) fn go_section(&mut self, section: Section) {
        self.menu = None;
        self.over = None;
        self.section = section;
        let folder = self.active_folder();
        match section {
            Section::Sessions => {}
            Section::Crew | Section::Schedules | Section::Vault | Section::NeedsYou => {
                self.act(UiAction::Crew(folder, CrewAsk::List));
            }
            Section::Chats => {
                self.act(UiAction::Crew(folder, CrewAsk::List));
                if matches!(self.views.chats_sub, ChatsSub::NewChat)
                    && let Some(first) = self.views.crew.chats.first()
                {
                    self.views.chats_sub = ChatsSub::Room(first.id.clone());
                }
            }
            Section::Extensions => self.request_ext_sub(self.views.ext_sub),
        }
    }

    /// Handles `⌘1`–`⌘6` and `⌘0` rail section shortcuts.
    pub(crate) fn section_key(&mut self, key: &KeyEvent) -> bool {
        let target = if key.is_command('1') {
            Section::Sessions
        } else if key.is_command('2') {
            Section::Crew
        } else if key.is_command('3') {
            Section::Chats
        } else if key.is_command('4') {
            Section::Extensions
        } else if key.is_command('5') {
            Section::Schedules
        } else if key.is_command('6') {
            Section::Vault
        } else if key.is_command('0') {
            Section::NeedsYou
        } else {
            return false;
        };
        self.go_section(target);
        true
    }

    /// Opens a specific Extensions sub-page inside the main window.
    pub(crate) fn go_ext_sub(&mut self, sub: ExtSub) {
        self.section = Section::Extensions;
        self.over = None;
        self.menu = None;
        self.views.ext_sub = sub;
        self.request_ext_sub(sub);
    }

    fn request_ext_sub(&self, sub: ExtSub) {
        let folder = self.active_folder();
        match sub {
            ExtSub::Servers => self.act(UiAction::Mcp(folder, McpAsk::List)),
            ExtSub::Skills => self.act(UiAction::Skills(folder, SkillsAsk::List)),
            ExtSub::Hooks => self.act(UiAction::Hooks(folder, HooksAsk::List)),
            ExtSub::Themes | ExtSub::OwnLook => self.act(UiAction::Looks(folder, LooksAsk::List)),
            ExtSub::Plugins | ExtSub::Marketplace => {}
        }
    }

    /// Submits the New Member form to `ez-server` (`CrewAsk::SaveMember`).
    pub(crate) fn save_new_member(&mut self, tx: &mut Tx) {
        let name = self.views.new_member.name.text.trim().to_owned();
        if name.is_empty() {
            return self.say("Give the new member a name first.".to_owned(), true, tx);
        }
        let slug = slug_of(&name);
        let tags: Vec<String> = self
            .views
            .new_member
            .tags
            .text
            .split(',')
            .map(|t| t.trim().trim_start_matches('#').to_owned())
            .filter(|t| !t.is_empty())
            .collect();
        let when = self.views.new_member.schedule_when.text.trim().to_owned();
        let task = self.views.new_member.schedule_task.text.trim().to_owned();
        let schedules = if when.is_empty() {
            Vec::new()
        } else {
            vec![CrewScheduleRow {
                when,
                task: if task.is_empty() {
                    "Check project".to_owned()
                } else {
                    task
                },
                enabled: true,
                valid: true,
            }]
        };
        let draft = CrewMemberDraft {
            slug: slug.clone(),
            name: name.clone(),
            role: non_empty(&self.views.new_member.role.text),
            does: self.views.new_member.does.text.trim().to_owned(),
            tags,
            model: non_empty(&self.views.new_member.model.text),
            look: Some(format!("jelly/{}", self.views.new_member.look.slug())),
            character: self.views.new_member.character.text.trim().to_owned(),
            schedules,
            place: CrewPlace::Project,
        };
        if self.live.is_some() {
            self.act(UiAction::Crew(
                self.active_folder(),
                CrewAsk::SaveMember(Box::new(draft)),
            ));
        } else {
            self.views.crew.members.push(local_member_row(draft));
        }
        self.views.new_member = MemberDraftForm::default();
        self.views.crew_sub = CrewSub::Member(slug);
        self.say(format!("{name} joined the crew."), false, tx);
    }

    /// Applies incoming `UiUpdate::Crew` news from `ez-server`.
    pub(crate) fn hear_crew(&mut self, news: CrewNews, tx: &mut Tx) {
        match news {
            CrewNews::List {
                members,
                roles,
                chats,
                meetings,
                problems,
            } => {
                self.views.crew.members = members;
                self.views.crew.roles = roles;
                self.views.crew.chats = chats;
                self.views.crew.meetings = meetings;
                self.views.crew.problems = problems;
            }
            CrewNews::ActionSessionStarted {
                session_id,
                owner,
                task,
                ..
            } => {
                self.section = Section::Sessions;
                self.show(&session_id, tx);
                self.say(format!("Started session for @{owner}: {task}"), false, tx);
            }
        }
    }

    /// True when the active screen displays animated 3D crew sprite sheets.
    #[must_use]
    pub(crate) fn shows_crew_sprites(&self) -> bool {
        matches!(
            self.section,
            Section::Crew | Section::Chats | Section::Schedules | Section::NeedsYou
        ) || (self.section == Section::Extensions && matches!(self.views.ext_sub, ExtSub::Themes | ExtSub::Marketplace))
    }

    /// Count of items waiting for the user across sessions, crew, and chats.
    #[must_use]
    pub(crate) fn needs_counts(&self) -> (usize, usize, usize) {
        let ses = self
            .sessions
            .iter()
            .filter(|r| r.standing == crate::session::Standing::NeedsYou)
            .count();
        let crew = self.views.crew_asks.len();
        let chats = usize::from(self.views.crew.chats.iter().any(|c| !c.messages.is_empty()));
        (ses, crew, chats)
    }

    /// What the prompt box says while it is empty.
    #[must_use]
    pub fn hint(&self) -> &'static str {
        match self.session().map(|row| row.standing) {
            _ if self.shown.is_none() => "Describe what you want to build\u{2026}",
            Some(crate::session::Standing::Working) => "Add something, or change direction\u{2026}",
            Some(crate::session::Standing::NeedsYou) => "Answer above, or say what to do instead\u{2026}",
            _ if self.tale.open_plan().is_some() => "Write what to change in the plan\u{2026}",
            Some(crate::session::Standing::Ready | crate::session::Standing::Done) | None => {
                "Ask for the next thing\u{2026}"
            }
        }
    }

    /// Populates sample crew, chats, meetings, and inline approval asks for design preview scenes.
    pub fn load_crew_sample(
        &mut self,
        members: Vec<CrewMemberRow>,
        roles: Vec<CrewRoleRow>,
        chats: Vec<CrewChatRow>,
        meetings: Vec<CrewMeetingRow>,
        asks: Vec<CrewPromptAsk>,
    ) {
        self.views.crew.members = members;
        self.views.crew.roles = roles;
        self.views.crew.chats = chats;
        self.views.crew.meetings = meetings;
        self.views.crew_asks = asks;
    }

    /// Selects the active chats sub-view (used by design scenes).
    pub fn set_chats_sub(&mut self, sub: ChatsSub) {
        self.views.chats_sub = sub;
    }

    /// Selects the active extensions sub-view (used by design scenes).
    pub fn set_ext_sub(&mut self, sub: ExtSub) {
        self.views.ext_sub = sub;
    }
}

fn non_empty(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn slug_of(name: &str) -> String {
    let mut out = String::new();
    let mut dash = true;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    out.trim_end_matches('-').to_owned()
}

fn local_member_row(draft: CrewMemberDraft) -> CrewMemberRow {
    CrewMemberRow {
        slug: draft.slug,
        name: draft.name,
        role_title: draft.role.clone(),
        role: draft.role,
        does: draft.does,
        tags: draft.tags,
        model: draft.model,
        look: draft.look,
        place: draft.place,
        status: if draft.schedules.is_empty() {
            "ready".to_owned()
        } else {
            "scheduled".to_owned()
        },
        schedules: draft.schedules,
        character: draft.character,
        notes: String::new(),
        allow: Vec::new(),
        deny: Vec::new(),
        skills: Vec::new(),
        tools: Vec::new(),
    }
}
