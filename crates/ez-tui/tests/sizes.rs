//! Every screen draws at every size, however small the window is.

use ez_core::Look;
use ez_protocol::{MemberState, ModelId, TokenUsage};
use ez_tui::store::{AppState, SavedSession, Screen, TranscriptItem};

mod frame;

const SCREENS: [Screen; 19] = [
    Screen::Intro,
    Screen::QuickStart,
    Screen::Onboarding,
    Screen::Home,
    Screen::Session,
    Screen::Palette,
    Screen::Models,
    Screen::Login,
    Screen::Sessions,
    Screen::Rewind,
    Screen::Diff,
    Screen::Usage,
    Screen::Context,
    Screen::Settings,
    Screen::Loaders,
    Screen::Keys,
    Screen::Doctor,
    Screen::Quit,
    Screen::ExitRecap,
];

fn worked_in(look: Look) -> AppState {
    let model = ModelId {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    let usage = TokenUsage {
        input_tokens: 9_000,
        output_tokens: 700,
        cache_read_tokens: 3_000,
        cache_write_tokens: 0,
    };
    state.look = look;
    state.view.id = "s-1".to_owned();
    state.view.usage = usage;
    state.view.context_tokens = 12_700;
    state.view.member_state = MemberState::Tool;
    state.view.transcript = vec![
        TranscriptItem::User {
            id: "m-1".to_owned(),
            at: "14:02".to_owned(),
            text: "make retries safe".to_owned(),
            steer: false,
        },
        TranscriptItem::Reply {
            at: "14:02".to_owned(),
            text: "Done.\n\n```ts\nconst a = 1\n```".to_owned(),
        },
        TranscriptItem::TurnEnd {
            at: "14:02".to_owned(),
            duration_ms: 4_100,
            usage,
            cost_micros: 20_000,
            context_tokens: 12_700,
            unpriced: false,
            failed: false,
        },
    ];
    state.sessions = vec![SavedSession {
        id: "s-1".to_owned(),
        title: "retries".to_owned(),
        folder: "/work/checkout".to_owned(),
        model: "anthropic/claude-sonnet-5-5".to_owned(),
        turns: 1,
        active_at: 0,
    }];
    let check = |group: &str, status| (group.to_owned(), "a check".to_owned(), status, "words".to_owned());
    state.doctor_rows = vec![
        check("terminal", "pass"),
        check("setup", "warn"),
        check("models", "fail"),
    ];
    state
}

#[test]
fn every_screen_draws_at_every_size() {
    for look in [Look::Void, Look::Mono] {
        let mut state = worked_in(look);
        for screen in SCREENS {
            state.screen = screen;
            for width in [0, 1, 19, 20, 60, 99, 100, 120, 200] {
                for height in [0, 1, 7, 8, 9, 12, 16, 24, 40, 60] {
                    state.tab = usize::from(height % 3);
                    let rows = frame::rows(&mut state, width, height);
                    assert_eq!(rows.len(), usize::from(height));
                }
            }
        }
    }
}
