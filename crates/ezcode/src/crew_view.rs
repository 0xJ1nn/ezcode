//! Crew sheet: renders live crew members, roles, statuses, and schedules reported by `ez-server` (`ez-crew`).

use ez_protocol::{CrewAsk, CrewMemberRow, CrewNews, CrewPlace, UiAction};
use rune::{El, ScrollSpec, col, row, text};

use crate::appearance::LooksState;
use crate::icons;
use crate::look::{BODY, Look, MEDIUM, SMALL, head};
use crate::over::Over;
use crate::parts::{accent_button, body, icon_button};
use crate::widgets::WidgetsState;
use crate::window::Window;

/// Width of the Crew overlay sheet.
pub const WIDE: f32 = 760.0;
const SIDE: f32 = 24.0;

/// Combined live desktop view state received from `ez-server` (`ez-crew`, `ez-looks`, `ez-widgets`).
#[derive(Debug, Default)]
pub struct DesktopViews {
    /// Live crew members loaded via `ez-crew`.
    pub crew: CrewState,
    /// Live look packs loaded via `ez-looks`.
    pub looks: LooksState,
    /// Live widget manifests and selection state loaded via `ez-widgets`.
    pub widgets: WidgetsState,
}

/// Live crew state received from `ez-server` (`UiUpdate::Crew`).
#[derive(Debug, Default)]
pub struct CrewState {
    /// Discovered crew members from `~/.config/ezcode/crew` and `<project>/.ez/crew`.
    pub members: Vec<CrewMemberRow>,
    /// Non-fatal problems reported while reading crew files.
    pub problems: Vec<String>,
}

impl Window {
    /// Opens the Crew sheet and requests live crew data from `ez-server`.
    pub(crate) fn open_crew(&mut self) {
        self.menu = None;
        self.over = Some(Over::Crew);
        self.act(UiAction::Crew(self.active_folder(), CrewAsk::List));
    }

    /// Applies incoming `UiUpdate::Crew` news from `ez-server`.
    pub(crate) fn hear_crew(&mut self, news: CrewNews) {
        let CrewNews::List { members, problems } = news;
        self.views.crew.members = members;
        self.views.crew.problems = problems;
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
}

/// Renders the Crew overlay sheet: empty state by default, or live member cards from `ez-crew`.
pub fn sheet(window: &Window, look: &Look) -> El {
    let title = text("Crew")
        .font(head(20.0, 500.0, 28.0, -0.2))
        .color(look.ink)
        .role("heading")
        .grow(1.0);
    let close =
        icon_button("close-crew", &icons::CLOSE, "Close", look.mut_, look).on_press(|w: &mut Window| w.over = None);
    let top = row()
        .w_full()
        .h(56.0)
        .pl(SIDE)
        .pr(16.0)
        .center_y()
        .child(title)
        .child(close);
    let content = body_content(window, look);
    let scroll = col()
        .key("crew-scroll")
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(content);
    col().w_full().child(top).child(scroll)
}

fn body_content(window: &Window, look: &Look) -> El {
    let members = &window.views.crew.members;
    let problems = &window.views.crew.problems;
    if members.is_empty() && problems.is_empty() {
        return empty_state(look);
    }
    let mut list = col().w_full().px(SIDE).pb(SIDE).gap(10.0);
    for problem in problems {
        list = list.child(text(problem.clone()).font(SMALL).color(look.acc).wrap());
    }
    for member in members {
        list = list.child(member_card(member, look));
    }
    list
}

fn empty_state(look: &Look) -> El {
    col()
        .w_full()
        .py(40.0)
        .px(SIDE)
        .gap(12.0)
        .items_center()
        .child(
            text("Who should work with you?")
                .font(head(22.0, 500.0, 28.0, -0.3))
                .color(look.ink),
        )
        .child(
            body(
                "ezCODE brings no default crew members. Make somebody with a role, a model, and a memory of their own in ~/.config/ezcode/crew/<name>/member.md.",
                look.mut_,
            )
            .wrap(),
        )
        .child(
            accent_button("crew-open-ext", "Open Extensions", look)
                .on_press(|w: &mut Window| w.open_extensions(crate::extensions::ExtTab::Skills)),
        )
}

fn member_card(member: &CrewMemberRow, look: &Look) -> El {
    let scope = match member.place {
        CrewPlace::User => "Personal",
        CrewPlace::Project => "This project",
    };
    let desc = if member.does.is_empty() {
        "Custom crew member".to_owned()
    } else {
        member.does.clone()
    };
    let mut meta = vec![format!("@{}", member.slug), scope.to_owned()];
    if let Some(role) = member.role_title.as_deref().or(member.role.as_deref()) {
        meta.push(role.to_owned());
    }
    if let Some(model) = &member.model {
        meta.push(model.clone());
    }
    if let Some(look_ref) = &member.look {
        meta.push(format!("look {look_ref}"));
    }
    if !member.schedules.is_empty() {
        let active = member.schedules.iter().filter(|s| s.enabled).count();
        meta.push(format!("{active}/{} schedule(s)", member.schedules.len()));
    }
    let details = col()
        .grow(1.0)
        .gap(2.0)
        .child(text(member.name.clone()).font(MEDIUM).color(look.ink))
        .child(text(desc).font(BODY).color(look.mut_).wrap())
        .child(text(meta.join(" · ")).font(SMALL).color(look.mut_));
    let badge = row()
        .px(8.0)
        .py(4.0)
        .radius(look.corner(6.0))
        .fill(look.fill2)
        .child(text(member.status.clone()).font(SMALL).color(look.ink));
    row()
        .key(format!("crew-{}", member.slug))
        .role("listitem")
        .label(format!("{}, {}", member.name, member.status))
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .center_y()
        .radius(look.corner(10.0))
        .fill(look.fill)
        .child(details)
        .child(badge)
}
