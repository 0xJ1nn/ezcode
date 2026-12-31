//! Extensions sheet: live MCP servers, Skills, and Hooks wired directly to `ez-server`.

use std::path::PathBuf;

use ez_protocol::{
    HooksAnswer, HooksAsk, HooksHere, McpAsk, McpNews, McpRow, McpToolRow, ServerStatus, SkillRow, SkillsAsk,
    SkillsNews, Source, UiAction,
};
use rune::{Color, El, ScrollSpec, col, row, text};

use crate::icons;
use crate::look::{BODY, Look, MEDIUM, SMALL, head};
use crate::parts::{accent_button, body, icon_button, quiet_button, raised_button, segments};
use crate::window::Window;

/// Width of the Extensions overlay sheet.
pub const WIDE: f32 = 820.0;
const SIDE: f32 = 24.0;

/// Active tab inside the Extensions sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExtTab {
    /// Connected and project MCP servers.
    #[default]
    Servers,
    /// Installed and project skills.
    Skills,
    /// User and project hooks.
    Hooks,
}

/// Live state received from `ez-server` for the active project folder.
#[derive(Debug, Default)]
pub struct ExtensionsState {
    /// Selected tab.
    pub tab: ExtTab,
    /// MCP servers reported by `UiUpdate::Mcp`.
    pub servers: Vec<McpRow>,
    /// MCP config problems reported by the server.
    pub mcp_problems: Vec<String>,
    /// Inspected server tools from `McpNews::Found`.
    pub inspected: Option<(String, Vec<McpToolRow>, Vec<String>)>,
    /// Skills reported by `UiUpdate::SkillsOf`.
    pub skills: Vec<SkillRow>,
    /// Hooks reported by `UiUpdate::Hooks`.
    pub hooks: HooksHere,
    /// Last error or status notice inside the Extensions sheet.
    pub note: Option<String>,
}

impl Window {
    /// Opens the Extensions sheet on `tab` and requests live data for the active folder from `ez-server`.
    pub(crate) fn open_extensions(&mut self, tab: ExtTab) {
        self.ext.tab = tab;
        self.ext.note = None;
        self.over = Some(crate::over::Over::Extensions);
        self.request_extensions(tab);
    }

    pub(crate) fn request_extensions(&self, tab: ExtTab) {
        let folder = self.active_folder();
        match tab {
            ExtTab::Servers => self.act(UiAction::Mcp(folder, McpAsk::List)),
            ExtTab::Skills => self.act(UiAction::Skills(folder, SkillsAsk::List)),
            ExtTab::Hooks => self.act(UiAction::Hooks(folder, HooksAsk::List)),
        }
    }

    pub(crate) fn active_folder(&self) -> PathBuf {
        self.project
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// Applies incoming `UiUpdate::Mcp` news.
    pub(crate) fn hear_mcp(&mut self, news: McpNews) {
        match news {
            McpNews::List { servers, problems } => {
                self.ext.servers = servers;
                self.ext.mcp_problems = problems;
            }
            McpNews::Found { name, tools, changed } => self.ext.inspected = Some((name, tools, changed)),
            McpNews::SignInPage { name, page } => self.ext.note = Some(format!("Sign in to {name}: {page}")),
            McpNews::SignedIn(name) => self.ext.note = Some(format!("Signed in to {name}.")),
            McpNews::SignedOut { name, note } => {
                self.ext.note = Some(note.unwrap_or_else(|| format!("Signed out of {name}.")));
            }
            McpNews::Failed { name, why } => self.ext.note = Some(format!("{name}: {why}")),
        }
    }

    /// Applies incoming `UiUpdate::SkillsOf` news.
    pub(crate) fn hear_skills(&mut self, news: SkillsNews) {
        match news {
            SkillsNews::List(skills) => self.ext.skills = skills,
            SkillsNews::Failed(why) => self.ext.note = Some(why),
            SkillsNews::Found { address, skills, .. } => {
                self.ext.note = Some(format!("Found {} skill(s) in {address}.", skills.len()));
            }
            SkillsNews::Text { name, .. } => self.ext.note = Some(format!("Loaded {name}.")),
            SkillsNews::Difference { name, text, .. } => {
                let msg = if text.is_empty() {
                    format!("{name} is up to date.")
                } else {
                    format!("Update available for {name}.")
                };
                self.ext.note = Some(msg);
            }
        }
    }

    /// Applies incoming `UiUpdate::Hooks` news.
    pub(crate) fn hear_hooks(&mut self, hooks: HooksHere) {
        self.ext.hooks = hooks;
    }
}

/// Renders the Extensions dialog sheet (Servers, Skills, Hooks).
pub fn sheet(window: &Window, look: &Look) -> El {
    let title = text("Extensions")
        .font(head(20.0, 500.0, 28.0, -0.2))
        .color(look.ink)
        .role("heading")
        .grow(1.0);
    let close = icon_button("close-ext", &icons::CLOSE, "Close", look.mut_, look).on_press(|w: &mut Window| {
        if w.ext.tab == ExtTab::Servers {
            w.act(UiAction::Mcp(w.active_folder(), McpAsk::Leave));
        }
        w.over = None;
    });
    let top = row()
        .w_full()
        .h(56.0)
        .pl(SIDE)
        .pr(16.0)
        .center_y()
        .child(title)
        .child(close);
    let tabs = segments("Extensions tabs", look)
        .child(tab_btn("Servers", ExtTab::Servers, window, look))
        .child(tab_btn("Skills", ExtTab::Skills, window, look))
        .child(tab_btn("Hooks", ExtTab::Hooks, window, look));
    let bar = row().w_full().px(SIDE).pb(12.0).child(tabs);
    let mut content = col().w_full().px(SIDE).pb(SIDE).gap(12.0);
    if let Some(note) = &window.ext.note {
        content = content.child(
            row()
                .w_full()
                .padding(10.0)
                .radius(look.corner(8.0))
                .fill(look.fill)
                .child(body(note.clone(), look.ink).wrap()),
        );
    }
    content = match window.ext.tab {
        ExtTab::Servers => servers_view(content, window, look),
        ExtTab::Skills => skills_view(content, window, look),
        ExtTab::Hooks => hooks_view(content, window, look),
    };
    let scroll = col()
        .key("ext-scroll")
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(content);
    col().w_full().child(top).child(bar).child(scroll)
}

fn tab_btn(label: &'static str, tab: ExtTab, window: &Window, look: &Look) -> El {
    let active = window.ext.tab == tab;
    let btn = row()
        .key(format!("ext-tab-{label}"))
        .role("radio")
        .label(label)
        .focusable(true)
        .h(28.0)
        .px(12.0)
        .center_y()
        .radius(look.corner(6.0))
        .child(
            text(label)
                .font(MEDIUM)
                .color(if active { look.ink } else { look.mut_ }),
        )
        .on_press(move |w: &mut Window| {
            w.ext.tab = tab;
            w.ext.note = None;
            w.request_extensions(tab);
        });
    if active { btn.fill(look.bg) } else { btn }
}

fn card(key: String, fill: Color, look: &Look) -> El {
    row()
        .key(key)
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .center_y()
        .radius(look.corner(10.0))
        .fill(fill)
}

fn servers_view(mut col_el: El, window: &Window, look: &Look) -> El {
    if window.ext.servers.is_empty() {
        return col_el.child(
            body(
                "No MCP servers configured yet. Add one in config.jsonc or .mcp.json.",
                look.mut_,
            )
            .wrap(),
        );
    }
    for row_item in &window.ext.servers {
        let name = row_item.name.clone();
        let scope = match row_item.source {
            Source::User => "Every project",
            Source::Project => "This project",
        };
        let actions = server_action_btn(&name, row_item.source, &row_item.status, look);
        let info = col()
            .grow(1.0)
            .gap(2.0)
            .child(text(row_item.name.clone()).font(MEDIUM).color(look.ink))
            .child(text(row_item.reached.clone()).font(SMALL).color(look.mut_).truncate())
            .child(
                text(format!("{scope} · {}", server_status_words(&row_item.status)))
                    .font(SMALL)
                    .color(look.mut_),
            );
        col_el = col_el.child(
            card(format!("mcp-{}", row_item.name), look.fill, look)
                .child(info)
                .child(actions),
        );
    }
    if let Some((name, tools, changed)) = &window.ext.inspected {
        col_el = col_el.child(inspected_box(name, tools, changed, look));
    }
    col_el
}

fn server_action_btn(name: &str, source: Source, status: &ServerStatus, look: &Look) -> El {
    let n = name.to_owned();
    let mut actions = row().gap(8.0).center_y();
    match status {
        ServerStatus::WaitingForYes | ServerStatus::Changed => {
            actions = actions.child(accent_button("look-mcp", "Look at tools", look).on_press(
                move |w: &mut Window| {
                    w.act(UiAction::Mcp(w.active_folder(), McpAsk::Look(n.clone())));
                },
            ));
        }
        ServerStatus::NeedsSignIn => {
            actions = actions.child(
                accent_button("signin-mcp", "Sign in", look).on_press(move |w: &mut Window| {
                    w.act(UiAction::Mcp(w.active_folder(), McpAsk::SignIn(n.clone())));
                }),
            );
        }
        ServerStatus::Ready { .. } if source == Source::Project => {
            actions = actions.child(
                quiet_button("forget-mcp", "Forget yes", look).on_press(move |w: &mut Window| {
                    w.act(UiAction::Mcp(w.active_folder(), McpAsk::Forget(n.clone())));
                }),
            );
        }
        _ => {}
    }
    actions
}

fn inspected_box(name: &str, tools: &[McpToolRow], changed: &[String], look: &Look) -> El {
    let approve_name = name.to_owned();
    let mut box_el = col()
        .w_full()
        .padding(12.0)
        .gap(6.0)
        .radius(look.corner(10.0))
        .fill(look.fill2)
        .child(
            text(format!("Tools of {name} ({})", tools.len()))
                .font(MEDIUM)
                .color(look.ink),
        );
    for diff in changed {
        box_el = box_el.child(text(diff.clone()).font(SMALL).color(look.acc));
    }
    for tool in tools.iter().take(12) {
        box_el = box_el.child(
            row()
                .gap(8.0)
                .child(text(tool.name.clone()).font(SMALL).color(look.ink))
                .child(text(tool.description.clone()).font(SMALL).color(look.mut_).truncate()),
        );
    }
    box_el.child(
        row()
            .pt(6.0)
            .gap(8.0)
            .child(
                accent_button("allow-mcp", "Use this server", look).on_press(move |w: &mut Window| {
                    w.act(UiAction::Mcp(w.active_folder(), McpAsk::Allow(approve_name.clone())));
                    w.ext.inspected = None;
                }),
            )
            .child(quiet_button("cancel-mcp", "Not now", look).on_press(|w: &mut Window| w.ext.inspected = None)),
    )
}

fn server_status_words(status: &ServerStatus) -> String {
    match status {
        ServerStatus::WaitingForYes => "Waits for your yes".to_owned(),
        ServerStatus::NeedsSignIn => "Wants you to sign in".to_owned(),
        ServerStatus::Starting => "Starting".to_owned(),
        ServerStatus::Ready { tools } => format!("{tools} tool(s) ready"),
        ServerStatus::Retrying { why } => format!("Retrying: {why}"),
        ServerStatus::Changed => "Changed since you said yes".to_owned(),
        ServerStatus::Stopped { why } => format!("Stopped: {why}"),
        ServerStatus::Disabled => "Off".to_owned(),
    }
}

fn skills_view(mut col_el: El, window: &Window, look: &Look) -> El {
    if window.ext.skills.is_empty() {
        return col_el.child(
            body(
                "No skills installed yet. Run `ez skills add owner/repo` or add SKILL.md files in .ez/skills/.",
                look.mut_,
            )
            .wrap(),
        );
    }
    for skill in &window.ext.skills {
        let origin = skill
            .origin
            .as_ref()
            .map_or_else(|| "Local".to_owned(), |o| o.address.clone());
        let info = col()
            .grow(1.0)
            .gap(2.0)
            .child(text(format!("/{}", skill.name)).font(MEDIUM).color(look.ink))
            .child(text(skill.description.clone()).font(BODY).color(look.mut_).wrap())
            .child(text(origin).font(SMALL).color(look.mut_));
        col_el = col_el.child(card(format!("skill-{}", skill.name), look.fill, look).child(info));
    }
    col_el
}

fn hooks_view(mut col_el: El, window: &Window, look: &Look) -> El {
    if let Some(problem) = &window.ext.hooks.problem {
        col_el = col_el.child(text(problem.clone()).font(SMALL).color(look.acc).wrap());
    }
    let own_count = window.ext.hooks.own.session_start.len()
        + window.ext.hooks.own.pre_tool_use.len()
        + window.ext.hooks.own.post_tool_use.len()
        + window.ext.hooks.own.stop.len();
    let own_info = col()
        .grow(1.0)
        .gap(2.0)
        .child(text("Your hooks").font(MEDIUM).color(look.ink))
        .child(
            text(format!("{own_count} hook group(s) configured in config.jsonc"))
                .font(SMALL)
                .color(look.mut_),
        );
    col_el = col_el.child(card("own-hooks".to_owned(), look.fill, look).child(own_info));
    if let Some(project) = &window.ext.hooks.project {
        let state_label = match project.answer {
            HooksAnswer::Yes => "Running in this project",
            HooksAnswer::None => "Waits for your yes (runs outside the sandbox)",
            HooksAnswer::ToOthers => "Changed since you said yes",
        };
        let hooks_copy = project.hooks.clone();
        let action = match project.answer {
            HooksAnswer::Yes => raised_button("forget-hooks", "Don't run", look)
                .on_press(|w: &mut Window| w.act(UiAction::Hooks(w.active_folder(), HooksAsk::Forget))),
            HooksAnswer::None | HooksAnswer::ToOthers => accent_button("allow-hooks", "Run project hooks", look)
                .on_press(move |w: &mut Window| {
                    w.act(UiAction::Hooks(w.active_folder(), HooksAsk::Allow(hooks_copy.clone())))
                }),
        };
        let proj_info = col()
            .grow(1.0)
            .gap(2.0)
            .child(text("Project hooks").font(MEDIUM).color(look.ink))
            .child(text(state_label).font(SMALL).color(look.mut_));
        col_el = col_el.child(
            card("project-hooks".to_owned(), look.fill2, look)
                .child(proj_info)
                .child(action),
        );
    }
    col_el
}
