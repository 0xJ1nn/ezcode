//! Live four-phase structured meeting view with 3D crew table, blind views, decision, and action-item sessions.

use ez_protocol::{CrewAsk, CrewMeetingRow, MeetingActionRow, UiAction};
use rune::{El, ScrollSpec, Tx, col, el, row, text, text_input};

use crate::chats_page::{gather_view, sheet_frame};
use crate::crew_sprites::{SpriteKind, SpriteSize, figure};
use crate::look::{BODY, Look, MEDIUM, SMALL, lies};
use crate::parts::{accent_button, body, button};
use crate::window::Window;

/// Renders a live or completed four-phase meeting with its outcome side panel.
pub fn view(window: &Window, id: &str, look: &Look) -> El {
    let Some(meeting) = window.views.crew.meetings.iter().find(|m| m.id == id) else {
        return gather_view(window, true, look);
    };
    let table = meeting_table(window, meeting, look);
    let right = meeting_panel(meeting, look);
    let left = sheet_frame(window, &meeting.question, table, look);
    row().w_full().grow(1.0).min_h(0.0).gap(8.0).child(left).child(right)
}

fn meeting_table(window: &Window, meeting: &CrewMeetingRow, look: &Look) -> El {
    let bar = phase_bar(&meeting.phase, look);
    let mut seats = row().w_full().justify_center().gap(12.0).py(12.0);
    for slug in &meeting.members {
        let sprite = SpriteKind::for_member(slug, None);
        seats = seats.child(
            col()
                .items_center()
                .gap(4.0)
                .child(figure(&window.sprites, sprite, SpriteSize::Card, slug))
                .child(text(slug.clone()).font(MEDIUM).color(look.ink)),
        );
    }
    let controls = meeting_controls(window, meeting, look);
    col()
        .w_full()
        .grow(1.0)
        .px(24.0)
        .pb(20.0)
        .gap(14.0)
        .child(bar)
        .child(seats)
        .child(el().grow(1.0))
        .child(col().w_full().items_center().child(controls))
}

fn phase_bar(phase: &str, look: &Look) -> El {
    let phases = ["alone", "differences", "decision", "action_items"];
    let labels = ["Everybody alone", "What differs", "Decision", "Who does what"];
    let cur = phases.iter().position(|p| *p == phase).unwrap_or(0);
    let mut bar = row().w_full().justify_center().gap(20.0).pt(8.0);
    for (i, label) in labels.iter().enumerate() {
        let active = i == cur;
        let done = i < cur;
        bar = bar.child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    row()
                        .size(20.0, 20.0)
                        .center()
                        .radius(10.0)
                        .fill(if active {
                            look.acc
                        } else if done {
                            look.fill2
                        } else {
                            look.fill
                        })
                        .child(text(format!("{}", i + 1)).font(SMALL).color(if active {
                            look.on_acc
                        } else {
                            look.ink
                        })),
                )
                .child(
                    text(*label)
                        .font(SMALL)
                        .color(if active { look.ink } else { look.mut_ }),
                ),
        );
    }
    bar
}

fn meeting_controls(window: &Window, meeting: &CrewMeetingRow, look: &Look) -> El {
    let note_in = text_input(&window.views.chats_form.meeting_note, BODY)
        .key("meet-note")
        .label("View or decision")
        .placeholder("Write a view or the final decision\u{2026}", look.mut_)
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .grow(1.0)
        .on_edit(|w: &mut Window| &mut w.views.chats_form.meeting_note);
    let task_in = text_input(&window.views.chats_form.action_task, BODY)
        .key("meet-task")
        .label("Action item")
        .placeholder("Optional follow-up task\u{2026}", look.mut_)
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .grow(1.0)
        .on_edit(|w: &mut Window| &mut w.views.chats_form.action_task);
    let next = advance_btn(meeting, look);
    col()
        .w_full()
        .max_w(640.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .padding(10.0)
                .radius(look.corner(10.0))
                .fill(look.fill)
                .child(note_in),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    row()
                        .grow(1.0)
                        .padding(10.0)
                        .radius(look.corner(10.0))
                        .fill(look.fill)
                        .child(task_in),
                )
                .child(next),
        )
}

fn advance_btn(meeting: &CrewMeetingRow, look: &Look) -> El {
    let mid = meeting.id.clone();
    let owner = meeting
        .members
        .first()
        .cloned()
        .unwrap_or_else(|| meeting.chair.clone());
    let phase = meeting.phase.clone();
    accent_button("meet-advance", "Advance phase", look).on_press(move |w: &mut Window, tx: &mut Tx| {
        let note = w.views.chats_form.meeting_note.text.trim().to_owned();
        let task = w.views.chats_form.action_task.text.trim().to_owned();
        let (member, decision, items) = if phase == "alone" {
            (Some(owner.clone()), None, Vec::new())
        } else {
            let items = if task.is_empty() {
                Vec::new()
            } else {
                vec![MeetingActionRow {
                    owner: owner.clone(),
                    task,
                }]
            };
            (None, (!note.is_empty()).then_some(note.clone()), items)
        };
        w.views.chats_form.meeting_note = rune::TextEdit::default();
        w.views.chats_form.action_task = rune::TextEdit::default();
        w.act(UiAction::Crew(
            w.active_folder(),
            CrewAsk::AdvanceMeeting {
                meeting_id: mid.clone(),
                member,
                note,
                decision,
                action_items: items,
            },
        ));
        w.say("Meeting updated.".to_owned(), false, tx);
    })
}

fn meeting_panel(meeting: &CrewMeetingRow, look: &Look) -> El {
    let decided = panel_card(
        "Decided",
        body(
            meeting
                .decision
                .clone()
                .unwrap_or_else(|| "Not decided yet.".to_owned()),
            look.ink,
        )
        .wrap(),
        look,
    );
    let inner = col()
        .w_full()
        .padding(14.0)
        .gap(12.0)
        .child(decided)
        .child(todos_card(meeting, look))
        .child(views_card(meeting, look));
    col()
        .w(360.0)
        .h_full()
        .radius(look.corner(16.0))
        .fill(look.up)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(
            row()
                .h(56.0)
                .px(16.0)
                .center_y()
                .child(text("What comes out of it").font(MEDIUM).color(look.ink)),
        )
        .child(col().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(inner))
}

fn panel_card(title: &str, inner: El, look: &Look) -> El {
    col()
        .w_full()
        .padding(12.0)
        .gap(6.0)
        .radius(look.corner(10.0))
        .fill(look.bg)
        .box_shadow(look.ring())
        .child(text(title.to_owned()).font(SMALL).color(look.mut_))
        .child(inner)
}

fn todos_card(meeting: &CrewMeetingRow, look: &Look) -> El {
    if meeting.action_items.is_empty() {
        return panel_card("To do", body("Comes last.", look.mut_), look);
    }
    let mut list = col().w_full().gap(8.0);
    for (idx, item) in meeting.action_items.iter().enumerate() {
        let mid = meeting.id.clone();
        list = list.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .child(text(item.task.clone()).font(BODY).color(look.ink).wrap())
                        .child(text(format!("@{}", item.owner)).font(SMALL).color(look.mut_)),
                )
                .child(
                    button("start-action-session", "Start", look).on_press(move |w: &mut Window| {
                        w.act(UiAction::Crew(
                            w.active_folder(),
                            CrewAsk::StartActionSession {
                                meeting_id: mid.clone(),
                                action_index: idx,
                            },
                        ));
                    }),
                ),
        );
    }
    panel_card("To do", list, look)
}

fn views_card(meeting: &CrewMeetingRow, look: &Look) -> El {
    let mut list = col().w_full().gap(6.0);
    for (slug, view) in &meeting.views {
        list = list.child(
            col()
                .child(text(slug.clone()).font(MEDIUM).color(look.ink))
                .child(body(view.clone(), look.mut_).wrap()),
        );
    }
    panel_card("Written before they talked", list, look)
}
