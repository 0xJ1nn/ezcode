//! Live `ez-widgets` manifest loading, auto-selection, and declarative form rendering.

use std::collections::BTreeSet;
use std::path::Path;

use ez_protocol::{WidgetCardRow, WidgetPart, WidgetScope, WidgetSignals, WidgetTone, WidgetsAsk, WidgetsNews};
use ez_widgets::{
    LoadedWidget, PicturePart, SessionSignals, Tone, WidgetId, WidgetPlace, WidgetSource, load_widgets, render_form,
    select_widgets,
};
use serde_json::{Value, json};

/// Loads widget manifests, runs `ez_widgets::select_widgets`, and renders declarative forms via `ez-widgets`.
pub(super) fn load_widgets_news(user_dir: Option<&Path>, project_root: &Path, ask: &WidgetsAsk) -> WidgetsNews {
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
