//! Declarative form renderer producing theme-aware native picture primitives (no HTML/JS).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::manifest::{FormLook, WidgetManifest, WidgetShow};

/// Semantic colour roles mapped to the active desktop theme by `ezcode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// Primary foreground ink.
    Ink,
    /// Muted secondary ink.
    Muted,
    /// Theme accent.
    Accent,
    /// Positive / passing state.
    Good,
    /// Error / failing state.
    Bad,
}

/// One native primitive drawn inside a widget card by the app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PicturePart {
    /// Large headline figure or title.
    Title {
        /// Text to display.
        text: String,
        /// Semantic colour role.
        tone: Tone,
    },
    /// One labelled progress bar (`0.0..=1.0`).
    Bar {
        /// Row label.
        label: String,
        /// Completed value.
        done: f64,
        /// Total value.
        total: f64,
    },
    /// Key-value or checklist row.
    Row {
        /// Left label.
        label: String,
        /// Right value.
        value: String,
        /// Semantic colour for the right value.
        tone: Tone,
    },
    /// Numeric sparkline / line chart points.
    Series {
        /// Ordered numeric samples.
        points: Vec<f64>,
        /// Optional unit suffix.
        unit: Option<String>,
    },
    /// Interactive native button (only fires actions allowed by the widget's permissions).
    Button {
        /// Accessible button label.
        label: String,
        /// Action identifier returned to the host.
        action: String,
    },
}

/// Complete picture rendered inside one widget card.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    /// Ordered parts rendered vertically inside the card.
    pub parts: Vec<PicturePart>,
}

/// Evaluates a declarative Form widget against `data` into native [`PicturePart`] primitives.
pub fn render_form(manifest: &WidgetManifest, data: &Value) -> Picture {
    let WidgetShow::Form { look, points, unit } = &manifest.show else {
        return Picture::default();
    };
    let target = points.as_deref().and_then(|ptr| data.pointer(ptr)).unwrap_or(data);
    let mut parts = Vec::new();
    match look {
        FormLook::Number => {
            let text = match (format_scalar(target), unit.as_deref()) {
                (val, Some(u)) => format!("{val} {u}"),
                (val, None) => val,
            };
            parts.push(PicturePart::Title { text, tone: Tone::Ink });
        }
        FormLook::Bar => {
            let done = target.get("done").and_then(Value::as_f64).unwrap_or(0.0);
            let total = target.get("total").and_then(Value::as_f64).unwrap_or(1.0).max(1.0);
            parts.push(PicturePart::Bar {
                label: manifest.name.clone(),
                done,
                total,
            });
        }
        FormLook::Line | FormLook::Spark => {
            let series = target
                .as_array()
                .map(|arr| arr.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default();
            parts.push(PicturePart::Series {
                points: series,
                unit: unit.clone(),
            });
        }
        FormLook::List | FormLook::Status | FormLook::Kv | FormLook::Grid | FormLook::Table => {
            render_collection(target, &mut parts);
        }
    }
    Picture { parts }
}

fn render_collection(value: &Value, parts: &mut Vec<PicturePart>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                parts.push(PicturePart::Row {
                    label: k.clone(),
                    value: format_scalar(v),
                    tone: Tone::Muted,
                });
            }
        }
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                let (label, val) = match item {
                    Value::Object(obj) => (
                        obj.get("label")
                            .or_else(|| obj.get("name"))
                            .and_then(Value::as_str)
                            .unwrap_or("item")
                            .to_owned(),
                        obj.get("value")
                            .or_else(|| obj.get("status"))
                            .map(format_scalar)
                            .unwrap_or_default(),
                    ),
                    other => (format!("{}", idx + 1), format_scalar(other)),
                };
                parts.push(PicturePart::Row {
                    label,
                    value: val,
                    tone: Tone::Ink,
                });
            }
        }
        other => parts.push(PicturePart::Title {
            text: format_scalar(other),
            tone: Tone::Ink,
        }),
    }
}

fn format_scalar(value: &Value) -> String {
    match value {
        Value::Null => "—".to_owned(),
        Value::Bool(b) => if *b { "yes" } else { "no" }.to_owned(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{PicturePart, render_form};
    use crate::manifest::{FormLook, WidgetManifest, WidgetShow, WidgetSource};

    #[test]
    fn renders_bar_and_series_form_widgets() {
        let bar = WidgetManifest {
            widget: 1,
            name: "Tests".to_owned(),
            about: "Pass count".to_owned(),
            icon: Some("flask".to_owned()),
            from: WidgetSource::Session {
                session: "tests".to_owned(),
            },
            every: Some("turn".to_owned()),
            show: WidgetShow::Form {
                look: FormLook::Bar,
                points: None,
                unit: None,
            },
            fits_file: None,
        };
        let pic = render_form(&bar, &json!({ "done": 42, "total": 50 }));
        assert_eq!(
            pic.parts,
            vec![PicturePart::Bar {
                label: "Tests".to_owned(),
                done: 42.0,
                total: 50.0
            }]
        );
    }
}
