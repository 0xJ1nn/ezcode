//! Crew sheet: starts empty ("Who should work with you?") and lists crew members saved in ~/.config/ezcode/crew or .ez/crew.

use std::path::PathBuf;

use rune::{El, ScrollSpec, col, row, text};

use crate::icons;
use crate::look::{BODY, Look, MEDIUM, SMALL, head};
use crate::parts::{accent_button, body, icon_button};
use crate::window::Window;

/// Width of the Crew overlay sheet.
pub const WIDE: f32 = 760.0;
const SIDE: f32 = 24.0;

/// Summary row for one crew member discovered on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrewSummary {
    /// Directory slug.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// One-line summary of what they do.
    pub does: String,
    /// Scope (`Personal` or `Project`).
    pub scope: &'static str,
}

/// Scans `~/.config/ezcode/crew` and `<project>/.ez/crew` for user-created members. Always empty by default.
pub fn discover_crew(project: Option<&PathBuf>) -> Vec<CrewSummary> {
    let mut out = Vec::new();
    if let Some(cfg_dir) = ez_protocol::home::config_dir() {
        scan(&cfg_dir.join("crew"), "Personal", &mut out);
    }
    if let Some(root) = project {
        scan(&root.join(".ez").join("crew"), "This project", &mut out);
    }
    out.sort_by(|a, b| a.slug.cmp(&b.slug));
    out
}

fn scan(dir: &std::path::Path, scope: &'static str, out: &mut Vec<CrewSummary>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let folder = entry.path();
        let md = folder.join("member.md");
        if !folder.is_dir() || !md.is_file() {
            continue;
        }
        let Some(slug) = folder.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
            continue;
        };
        let raw = std::fs::read_to_string(&md).unwrap_or_default();
        let mut name = slug.clone();
        let mut does = String::new();
        for line in raw.lines().take(24) {
            if let Some(v) = line.strip_prefix("name:") {
                let v = v.trim().trim_matches('"');
                if !v.is_empty() {
                    name = v.to_owned();
                }
            } else if let Some(v) = line.strip_prefix("does:") {
                does = v.trim().trim_matches('"').to_owned();
            }
        }
        out.push(CrewSummary {
            slug,
            name,
            does,
            scope,
        });
    }
}

impl Window {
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

/// Renders the Crew overlay sheet faithfully: empty state by default, or live member cards.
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
    let members = discover_crew(window.project.as_ref());
    let content = if members.is_empty() {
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
    } else {
        let mut list = col().w_full().px(SIDE).pb(SIDE).gap(10.0);
        for m in members {
            let desc = if m.does.is_empty() {
                "Custom crew member".to_owned()
            } else {
                m.does
            };
            list = list.child(
                row()
                    .key(format!("crew-{}", m.slug))
                    .w_full()
                    .padding(12.0)
                    .gap(12.0)
                    .center_y()
                    .radius(look.corner(10.0))
                    .fill(look.fill)
                    .child(
                        col()
                            .grow(1.0)
                            .gap(2.0)
                            .child(text(m.name).font(MEDIUM).color(look.ink))
                            .child(text(desc).font(BODY).color(look.mut_).wrap())
                            .child(text(format!("@{} · {}", m.slug, m.scope)).font(SMALL).color(look.mut_)),
                    )
                    .child(text(format!("crew/{}/member.md", m.slug)).font(SMALL).color(look.mut_)),
            );
        }
        list
    };
    let scroll = col()
        .key("crew-scroll")
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(content);
    col().w_full().child(top).child(scroll)
}
