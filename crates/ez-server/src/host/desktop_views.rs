//! Live crew, look-pack, and widget loaders backed by `ez-crew`, `ez-looks`, and `ez-widgets`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ez_crew::{MemberPlace, Role, load_crew, load_roles, parse_schedule};
use ez_looks::{LoadedPack, LookSpec, PackPlace, ResolvedLook, load_packs, resolve_state};
use ez_protocol::{
    CrewAsk, CrewMemberRow, CrewNews, CrewPlace, CrewScheduleRow, LookEntryRow, LookPackPlace, LookPackRow, LooksAsk,
    LooksNews, UiUpdate, WidgetCardRow, WidgetPart, WidgetScope, WidgetSignals, WidgetTone, WidgetsAsk, WidgetsNews,
};
use ez_widgets::{
    LoadedWidget, PicturePart, SessionSignals, Tone, WidgetId, WidgetPlace, WidgetSource, load_widgets, render_form,
    select_widgets,
};
use serde_json::{Value, json};

use crate::host::{Host, WindowId};

impl Host {
    /// Loads crew members and roles for `folder` using `ez-crew` and replies with `UiUpdate::Crew`.
    pub(super) fn crew(&self, window: WindowId, folder: PathBuf, _ask: CrewAsk) {
        let Some(open) = self.windows.get(&window) else {
            return;
        };
        let updates = open.updates.clone();
        let active_work = self.sessions.values().any(|slot| slot.works);
        tokio::task::spawn_blocking(move || {
            let user_dir = user_config_subdir("crew");
            let news = load_crew_news(user_dir.as_deref(), &folder, active_work);
            let _ = updates.send(UiUpdate::Crew(folder, news));
        });
    }

    /// Loads look packs for `folder` using `ez-looks` and replies with `UiUpdate::Looks`.
    pub(super) fn looks(&self, window: WindowId, folder: PathBuf, _ask: LooksAsk) {
        let Some(open) = self.windows.get(&window) else {
            return;
        };
        let updates = open.updates.clone();
        tokio::task::spawn_blocking(move || {
            let user_dir = user_config_subdir("packs");
            let news = load_looks_news(user_dir.as_deref(), &folder);
            let _ = updates.send(UiUpdate::Looks(folder, news));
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
            let news = load_widgets_news(user_dir.as_deref(), &folder, &ask);
            let _ = updates.send(UiUpdate::Widgets(folder, news));
        });
    }
}

fn user_config_subdir(name: &str) -> Option<PathBuf> {
    ez_core::user_config_path()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .map(|dir| dir.join(name))
}

/// Loads crew members, resolves role titles, and validates schedules via `ez-crew`.
pub(crate) fn load_crew_news(user_dir: Option<&Path>, project_root: &Path, active_work: bool) -> CrewNews {
    let project_crew = project_root.join(".ez").join("crew");
    let user_roles = user_dir.and_then(Path::parent).map(|dir| dir.join("roles"));
    let project_roles = project_root.join(".ez").join("roles");
    let mut problems = Vec::new();
    let mut roles: BTreeMap<String, Role> = BTreeMap::new();
    for dir in user_roles.iter().chain(std::iter::once(&project_roles)) {
        match load_roles(dir) {
            Ok(list) => {
                for role in list {
                    roles.insert(role.slug.clone(), role);
                }
            }
            Err(error) => problems.push(error.to_string()),
        }
    }
    let members = match load_crew(user_dir, Some(&project_crew)) {
        Ok(list) => list
            .into_iter()
            .map(|member| member_row(member, &roles, active_work))
            .collect(),
        Err(error) => {
            problems.push(error.to_string());
            Vec::new()
        }
    };
    CrewNews::List { members, problems }
}

fn member_row(member: ez_crew::Member, roles: &BTreeMap<String, Role>, active_work: bool) -> CrewMemberRow {
    let role_title = member
        .role
        .as_deref()
        .and_then(|slug| roles.get(slug))
        .map(|role| role.name.clone());
    let schedules: Vec<CrewScheduleRow> = member
        .schedules
        .iter()
        .map(|sched| CrewScheduleRow {
            when: sched.when.clone(),
            task: sched.task.clone(),
            enabled: sched.enabled,
            valid: parse_schedule(&sched.when).is_some(),
        })
        .collect();
    let status = if active_work {
        "working"
    } else if schedules.iter().any(|sched| sched.enabled) {
        "scheduled"
    } else {
        "ready"
    };
    CrewMemberRow {
        slug: member.slug,
        name: member.name,
        role: member.role,
        role_title,
        does: member.does,
        tags: member.tags,
        model: member.model,
        look: member.look,
        place: match member.place {
            MemberPlace::User => CrewPlace::User,
            MemberPlace::Project => CrewPlace::Project,
        },
        status: status.to_owned(),
        schedules,
    }
}

/// Discovers look packs and resolves their `here` look states via `ez-looks`.
pub(crate) fn load_looks_news(user_dir: Option<&Path>, project_root: &Path) -> LooksNews {
    let project_packs = project_root.join(".ez").join("packs");
    let mut problems = Vec::new();
    let packs = match load_packs(user_dir, Some(&project_packs)) {
        Ok(list) => list.into_iter().map(pack_row).collect(),
        Err(error) => {
            problems.push(error.to_string());
            Vec::new()
        }
    };
    LooksNews::List { packs, problems }
}

fn pack_row(pack: LoadedPack) -> LookPackRow {
    let looks = pack
        .manifest
        .looks
        .iter()
        .map(|(id, spec)| {
            let (name, kind) = match spec {
                LookSpec::Picture { name, .. } => (name.clone(), "picture"),
                LookSpec::Sheet { name, .. } => (name.clone(), "sheet"),
                LookSpec::Model { name, .. } => (name.clone(), "model"),
                LookSpec::Soft { name, .. } => (name.clone(), "soft"),
            };
            let resolved_state = match resolve_state(&pack, id, "here") {
                Some(ResolvedLook::Picture { matched_state, .. } | ResolvedLook::Sheet { matched_state, .. }) => {
                    matched_state
                }
                Some(ResolvedLook::Model { state, .. } | ResolvedLook::Soft { state, .. }) => state,
                None => "missing".to_owned(),
            };
            LookEntryRow {
                id: id.clone(),
                name,
                kind: kind.to_owned(),
                resolved_state,
            }
        })
        .collect();
    LookPackRow {
        name: pack.manifest.name,
        title: pack.manifest.title,
        about: pack.manifest.about,
        by: pack.manifest.by,
        license: pack.manifest.license,
        place: match pack.place {
            PackPlace::Builtin => LookPackPlace::Builtin,
            PackPlace::User => LookPackPlace::User,
            PackPlace::Project => LookPackPlace::Project,
        },
        looks,
        has_background: pack.manifest.background.is_some(),
    }
}

/// Loads widget manifests, runs `ez_widgets::select_widgets`, and renders declarative forms via `ez-widgets`.
pub(crate) fn load_widgets_news(user_dir: Option<&Path>, project_root: &Path, ask: &WidgetsAsk) -> WidgetsNews {
    let WidgetsAsk::Load { signals, dismissed } = ask;
    let project_widgets = project_root.join(".ez").join("widgets");
    let mut problems = Vec::new();
    let loaded = match load_widgets(user_dir, Some(&project_widgets)) {
        Ok(list) => list,
        Err(error) => {
            problems.push(error.to_string());
            Vec::new()
        }
    };
    let pinned: Vec<WidgetId> = loaded
        .iter()
        .filter(|widget| widget.place == WidgetPlace::Pinned)
        .map(|widget| WidgetId::Custom(widget.slug.clone()))
        .collect();
    let dismissed_set: BTreeSet<WidgetId> = dismissed
        .iter()
        .flat_map(|slug| [WidgetId::Custom(slug.clone()), WidgetId::Builtin(slug.clone())])
        .collect();
    let selected = select_widgets(
        &pinned,
        &session_signals(signals),
        &loaded,
        Some(project_root),
        &dismissed_set,
    );
    let selected_builtins: Vec<String> = selected
        .iter()
        .filter_map(|id| match id {
            WidgetId::Builtin(name) => Some(name.clone()),
            WidgetId::Custom(_) => None,
        })
        .collect();
    let selected_custom: BTreeSet<&str> = selected
        .iter()
        .filter_map(|id| match id {
            WidgetId::Custom(slug) => Some(slug.as_str()),
            WidgetId::Builtin(_) => None,
        })
        .collect();
    let custom = loaded
        .into_iter()
        .map(|widget| widget_row(widget, project_root, signals, &selected_custom))
        .collect();
    WidgetsNews::Loaded {
        selected_builtins,
        custom,
        problems,
    }
}

fn widget_row(
    widget: LoadedWidget,
    project_root: &Path,
    signals: &WidgetSignals,
    selected_custom: &BTreeSet<&str>,
) -> WidgetCardRow {
    let data = source_data(&widget.manifest.from, project_root, signals);
    let picture = render_form(&widget.manifest, &data);
    let parts = picture.parts.into_iter().map(convert_part).collect();
    let selected = selected_custom.contains(widget.slug.as_str());
    WidgetCardRow {
        slug: widget.slug,
        name: widget.manifest.name,
        about: widget.manifest.about,
        place: match widget.place {
            WidgetPlace::Pinned => WidgetScope::Pinned,
            WidgetPlace::Project => WidgetScope::Project,
            WidgetPlace::Session => WidgetScope::Session,
        },
        selected,
        parts,
    }
}

fn session_signals(signals: &WidgetSignals) -> SessionSignals {
    SessionSignals {
        has_changes: signals.has_changes,
        has_plan: signals.has_plan,
        tests_ran: signals.tests_ran,
        has_local_server: signals.has_local_server,
        has_pull_request: signals.has_pull_request,
        has_active_crew: signals.has_active_crew,
    }
}

fn source_data(source: &WidgetSource, project_root: &Path, signals: &WidgetSignals) -> Value {
    match source {
        WidgetSource::File { file, read } => read_file_source(project_root, file, read),
        WidgetSource::Git { git } => match git.as_str() {
            "branch" => json!(crate::branch(project_root).unwrap_or_else(|| "detached".to_owned())),
            _ => json!({ "branch": crate::branch(project_root).unwrap_or_else(|| "none".to_owned()) }),
        },
        WidgetSource::Session { session } => match session.as_str() {
            "changes" => json!({ "active": signals.has_changes }),
            "todo" => json!({ "active": signals.has_plan }),
            "tests" => json!({ "done": u8::from(signals.tests_ran), "total": 1 }),
            "crew" => json!({ "active": signals.has_active_crew }),
            other => json!({ "source": other }),
        },
        WidgetSource::Command { .. } | WidgetSource::Mcp { .. } => json!({ "status": "needs approval" }),
    }
}

fn read_file_source(project_root: &Path, rel: &str, read: &str) -> Value {
    if !ez_widgets::manifest::is_safe_relative(rel) {
        return Value::Null;
    }
    let Ok(raw) = std::fs::read_to_string(project_root.join(rel)) else {
        return Value::Null;
    };
    match read {
        "checklist" => parse_checklist(&raw),
        "json" => serde_json::from_str(&raw).unwrap_or(Value::Null),
        "number" => raw.trim().parse::<f64>().map_or(Value::Null, |n| json!(n)),
        "lines" => Value::Array(
            raw.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(|line| Value::String(line.to_owned()))
                .collect(),
        ),
        _ => Value::String(raw.lines().next().unwrap_or_default().to_owned()),
    }
}

fn parse_checklist(raw: &str) -> Value {
    let mut done = 0u64;
    let mut total = 0u64;
    let mut items = Vec::new();
    for line in raw.lines().map(str::trim) {
        if let Some(rest) = line
            .strip_prefix("- [x] ")
            .or_else(|| line.strip_prefix("- [X] "))
            .or_else(|| line.strip_prefix("* [x] "))
        {
            done += 1;
            total += 1;
            items.push(json!({ "label": rest.trim(), "status": "done" }));
        } else if let Some(rest) = line.strip_prefix("- [ ] ").or_else(|| line.strip_prefix("* [ ] ")) {
            total += 1;
            items.push(json!({ "label": rest.trim(), "status": "open" }));
        }
    }
    json!({ "done": done, "total": total, "items": items })
}

fn convert_part(part: PicturePart) -> WidgetPart {
    match part {
        PicturePart::Title { text, tone } => WidgetPart::Title {
            text,
            tone: convert_tone(tone),
        },
        PicturePart::Bar { label, done, total } => {
            let ratio = if total > 0.0 {
                (done / total).clamp(0.0, 1.0)
            } else {
                0.0
            };
            WidgetPart::Bar {
                label,
                done: format_num(done),
                total: format_num(total),
                percent: (ratio * 100.0).round() as u8,
            }
        }
        PicturePart::Row { label, value, tone } => WidgetPart::Row {
            label,
            value,
            tone: convert_tone(tone),
        },
        PicturePart::Series { points, unit } => WidgetPart::Series {
            points: points.into_iter().map(format_num).collect(),
            unit,
        },
        PicturePart::Button { label, action } => WidgetPart::Button { label, action },
    }
}

fn convert_tone(tone: Tone) -> WidgetTone {
    match tone {
        Tone::Ink => WidgetTone::Ink,
        Tone::Muted => WidgetTone::Muted,
        Tone::Accent => WidgetTone::Accent,
        Tone::Good => WidgetTone::Good,
        Tone::Bad => WidgetTone::Bad,
    }
}

fn format_num(n: f64) -> String {
    if (n - n.trunc()).abs() < f64::EPSILON {
        format!("{}", n as i64)
    } else {
        format!("{n:.1}")
    }
}
