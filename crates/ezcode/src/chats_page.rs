//! Group Chats room and New Chat / New Meeting picker wired to `ez-server` (`ez-crew`).

use ez_protocol::{CrewAsk, CrewChatRow, UiAction};
use rune::{El, ScrollSpec, Tx, col, el, row, text, text_input};

use crate::crew_sprites::{SpriteKind, SpriteSize, figure};
use crate::crew_view::ChatsSub;
use crate::icons;
use crate::look::{BODY, Look, MEDIUM, SMALL, head, lies, ring};
use crate::parts::{accent_button, body, icon_button, quiet_button};
use crate::window::Window;

/// Renders the active Chats section sub-view.
pub fn page(window: &Window, look: &Look) -> El {
    match &window.views.chats_sub {
        ChatsSub::Room(id) => room_view(window, id, look),
        ChatsSub::Meeting(id) => crate::meeting_page::view(window, id, look),
        ChatsSub::NewChat => gather_view(window, false, look),
        ChatsSub::NewMeeting => gather_view(window, true, look),
    }
}

fn room_view(window: &Window, id: &str, look: &Look) -> El {
    let Some(chat) = window.views.crew.chats.iter().find(|c| c.id == id) else {
        return gather_view(window, false, look);
    };
    let title = format!("{} ({} and you)", chat.title, chat.members.len());
    let mut stream = col().w_full().max_w(720.0).px(24.0).py(16.0).gap(14.0);
    if !chat.purpose.is_empty() {
        stream = stream.child(body(chat.purpose.clone(), look.mut_));
    }
    if chat.messages.is_empty() {
        stream = stream.child(body(
            "No messages yet. Mention a member with @name or a group with #tag.",
            look.mut_,
        ));
    } else {
        for msg in &chat.messages {
            stream = stream.child(chat_msg(window, msg, look));
        }
    }
    let dock = chat_dock(window, chat, look);
    let inner = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            col()
                .key(format!("chat-scroll-{}", chat.id))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(col().w_full().items_center().child(stream)),
        )
        .child(col().w_full().items_center().child(dock));
    sheet_frame(window, &title, inner, look)
}

fn chat_msg(window: &Window, msg: &ez_protocol::CrewChatMessageRow, look: &Look) -> El {
    if msg.from == "you" {
        return row().w_full().justify_end().child(
            col()
                .max_w(520.0)
                .px(14.0)
                .py(10.0)
                .gap(4.0)
                .radius(look.corner(14.0))
                .fill(look.fill2)
                .child(body(msg.body.clone(), look.ink).wrap())
                .child(mention_line(&msg.mentions, look)),
        );
    }
    let sprite = SpriteKind::for_member(&msg.from, None);
    row()
        .w_full()
        .gap(12.0)
        .child(figure(&window.sprites, sprite, SpriteSize::Row, &msg.from))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(
                    row()
                        .gap(8.0)
                        .child(text(msg.from.clone()).font(MEDIUM).color(look.ink))
                        .child(text(msg.at.clone()).font(SMALL).color(look.mut_)),
                )
                .child(body(msg.body.clone(), look.ink).wrap())
                .child(mention_line(&msg.mentions, look)),
        )
}

fn mention_line(mentions: &[String], look: &Look) -> El {
    if mentions.is_empty() {
        return el();
    }
    let names = mentions.iter().map(|m| format!("@{m}")).collect::<Vec<_>>().join(" ");
    text(format!("Notified {names}")).font(SMALL).color(look.acc)
}

fn chat_dock(window: &Window, chat: &CrewChatRow, look: &Look) -> El {
    let chips = chat_chips(chat, look);
    let chat_id = chat.id.clone();
    let input = text_input(&window.views.chats_form.message, BODY)
        .key("chat-input")
        .label("Write to chat")
        .placeholder(
            format!("Write to {}, or call with @ or #\u{2026}", chat.title),
            look.mut_,
        )
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .grow(1.0)
        .on_edit(|w: &mut Window| &mut w.views.chats_form.message);
    let send = accent_button("chat-send", "Send", look).on_press(move |w: &mut Window, tx: &mut Tx| {
        let body = w.views.chats_form.message.text.trim().to_owned();
        if body.is_empty() {
            return;
        }
        w.views.chats_form.message = rune::TextEdit::default();
        w.act(UiAction::Crew(
            w.active_folder(),
            CrewAsk::SendChat {
                chat_id: chat_id.clone(),
                from: "you".to_owned(),
                body,
            },
        ));
        w.say("Message sent.".to_owned(), false, tx);
    });
    col()
        .w_full()
        .max_w(720.0)
        .px(24.0)
        .pb(20.0)
        .gap(8.0)
        .child(chips)
        .child(
            row()
                .w_full()
                .padding(10.0)
                .gap(10.0)
                .center_y()
                .radius(look.corner(14.0))
                .fill(look.up)
                .box_shadow(look.ring())
                .child(input)
                .child(send),
        )
}

fn chat_chips(chat: &CrewChatRow, look: &Look) -> El {
    let mut chips = row().w_full().gap(6.0).center_y();
    for slug in chat.members.iter().take(4) {
        chips = chips.child(chip(
            &format!("chip-{slug}"),
            &format!("@{slug}"),
            format!("@{slug} "),
            look,
        ));
    }
    for tag in chat.tags.iter().take(2) {
        chips = chips.child(chip(
            &format!("chip-tag-{tag}"),
            &format!("#{tag}"),
            format!("#{tag} "),
            look,
        ));
    }
    chips.child(el().grow(1.0)).child(
        quiet_button("chat-meet-about", "Meet about this", look)
            .on_press(|w: &mut Window| w.views.chats_sub = ChatsSub::NewMeeting),
    )
}

fn chip(key: &str, label: &str, token: String, look: &Look) -> El {
    row()
        .key(key.to_owned())
        .role("button")
        .label(format!("Mention {label}"))
        .focusable(true)
        .h(26.0)
        .px(10.0)
        .center_y()
        .radius(13.0)
        .fill(look.fill)
        .hover_fill(look.fill2)
        .child(text(label.to_owned()).font(SMALL).color(look.ink))
        .on_press(move |w: &mut Window| w.views.chats_form.message.insert(&token))
}

/// Interactive picker to start a new Group Chat or Structured Meeting.
pub(crate) fn gather_view(window: &Window, is_meeting: bool, look: &Look) -> El {
    let title = if is_meeting { "New meeting" } else { "New chat" };
    let heading = if is_meeting {
        "What should be decided?"
    } else {
        "Who do you want to talk to?"
    };
    let body_el = col()
        .w_full()
        .max_w(800.0)
        .px(28.0)
        .py(20.0)
        .gap(16.0)
        .child(text(heading).font(head(24.0, 500.0, 32.0, -0.4)).color(look.ink))
        .child(gather_fields(window, is_meeting, look))
        .child(gather_seats(window, look))
        .child(row().w_full().justify_end().child(gather_start_btn(is_meeting, look)));
    sheet_frame(
        window,
        title,
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(col().w_full().items_center().child(body_el)),
        look,
    )
}

fn gather_seats(window: &Window, look: &Look) -> El {
    let mut seats = row().w_full().gap(10.0).flex_wrap();
    for m in &window.views.crew.members {
        let on = window.views.chats_form.picked.contains(&m.slug);
        let slug = m.slug.clone();
        let sprite = SpriteKind::for_member(&m.slug, m.look.as_deref());
        seats = seats.child(
            col()
                .key(format!("seat-{}", m.slug))
                .role("checkbox")
                .label(m.name.clone())
                .checked(on)
                .focusable(true)
                .w(148.0)
                .padding(10.0)
                .items_center()
                .gap(4.0)
                .radius(look.corner(12.0))
                .fill(if on { look.up } else { look.fill })
                .box_shadow(if on { ring(look.acc) } else { look.ring() })
                .child(figure(&window.sprites, sprite, SpriteSize::Card, &m.name))
                .child(text(m.name.clone()).font(MEDIUM).color(look.ink))
                .on_press(move |w: &mut Window| {
                    if let Some(pos) = w.views.chats_form.picked.iter().position(|s| s == &slug) {
                        w.views.chats_form.picked.remove(pos);
                    } else {
                        w.views.chats_form.picked.push(slug.clone());
                    }
                }),
        );
    }
    seats
}

fn gather_fields(window: &Window, is_meeting: bool, look: &Look) -> El {
    if is_meeting {
        return row()
            .w_full()
            .padding(10.0)
            .radius(look.corner(10.0))
            .fill(look.up)
            .box_shadow(look.ring())
            .child(
                text_input(&window.views.chats_form.meeting_question, BODY)
                    .key("new-meet-q")
                    .label("Meeting question")
                    .placeholder("Where do background jobs live?", look.mut_)
                    .color(look.ink)
                    .caret(look.acc, look.acc.alpha(0.32))
                    .w_full()
                    .on_edit(|w: &mut Window| &mut w.views.chats_form.meeting_question),
            );
    }
    col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .padding(10.0)
                .radius(look.corner(10.0))
                .fill(look.up)
                .box_shadow(look.ring())
                .child(
                    text_input(&window.views.chats_form.chat_title, BODY)
                        .key("new-chat-title")
                        .label("Chat title")
                        .placeholder("Release", look.mut_)
                        .color(look.ink)
                        .caret(look.acc, look.acc.alpha(0.32))
                        .w_full()
                        .on_edit(|w: &mut Window| &mut w.views.chats_form.chat_title),
                ),
        )
        .child(
            row()
                .w_full()
                .padding(10.0)
                .radius(look.corner(10.0))
                .fill(look.up)
                .box_shadow(look.ring())
                .child(
                    text_input(&window.views.chats_form.chat_purpose, BODY)
                        .key("new-chat-purpose")
                        .label("Purpose")
                        .placeholder("Ship each version cleanly", look.mut_)
                        .color(look.ink)
                        .caret(look.acc, look.acc.alpha(0.32))
                        .w_full()
                        .on_edit(|w: &mut Window| &mut w.views.chats_form.chat_purpose),
                ),
        )
}

fn gather_start_btn(is_meeting: bool, look: &Look) -> El {
    accent_button(
        "gather-start",
        if is_meeting { "Start meeting" } else { "Open chat" },
        look,
    )
    .on_press(move |w: &mut Window, tx: &mut Tx| {
        let picked = if w.views.chats_form.picked.is_empty() {
            w.views.crew.members.iter().map(|m| m.slug.clone()).collect()
        } else {
            w.views.chats_form.picked.clone()
        };
        if is_meeting {
            let q = w.views.chats_form.meeting_question.text.trim().to_owned();
            if q.is_empty() {
                return w.say("Write the question to decide first.".to_owned(), true, tx);
            }
            let chair = picked.first().cloned().unwrap_or_else(|| "you".to_owned());
            w.act(UiAction::Crew(
                w.active_folder(),
                CrewAsk::CreateMeeting {
                    question: q,
                    members: picked,
                    chair,
                },
            ));
            w.views.chats_form.meeting_question = rune::TextEdit::default();
            w.say("Meeting started.".to_owned(), false, tx);
        } else {
            let t = w.views.chats_form.chat_title.text.trim().to_owned();
            if t.is_empty() {
                return w.say("Give the chat a name first.".to_owned(), true, tx);
            }
            let p = w.views.chats_form.chat_purpose.text.trim().to_owned();
            w.act(UiAction::Crew(
                w.active_folder(),
                CrewAsk::CreateChat {
                    title: t,
                    purpose: p,
                    members: picked,
                    tags: Vec::new(),
                },
            ));
            w.views.chats_form.chat_title = rune::TextEdit::default();
            w.views.chats_form.chat_purpose = rune::TextEdit::default();
            w.say("Chat created.".to_owned(), false, tx);
        }
    })
}

/// Rounded main sheet frame shared by Chats and Meetings.
pub(crate) fn sheet_frame(window: &Window, title: &str, inner: El, look: &Look) -> El {
    let left = if window.side {
        row().grow(1.0)
    } else {
        row().grow(1.0).child(
            icon_button("show-side", &icons::SIDE_LEFT, "Show sidebar", look.mut_, look)
                .on_press(|w: &mut Window| w.side = true),
        )
    };
    let top = row()
        .window_drag()
        .h(56.0)
        .px(16.0)
        .center_y()
        .child(left)
        .child(text(title.to_owned()).font(MEDIUM).color(look.ink).truncate())
        .child(row().grow(1.0));
    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .radius(look.corner(16.0))
        .fill(look.bg)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(top)
        .child(inner)
}
