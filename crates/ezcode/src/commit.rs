//! The Commit button: asks the session to commit what it changed, as `/commit` does in the terminal.

use rune::{El, Icon, Tx, icon};

use crate::icons;
use crate::look::Look;
use crate::menu::{Menu, heading, item, list, signed};
use crate::parts::button;
use crate::window::Window;

/// What is to be done with the changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wish {
    Commit,
    Push,
    PullRequest,
}

impl Wish {
    const ALL: [Self; 3] = [Self::Commit, Self::Push, Self::PullRequest];

    const fn name(self) -> &'static str {
        match self {
            Self::Commit => "Commit",
            Self::Push => "Commit and push",
            Self::PullRequest => "Open a pull request",
        }
    }

    const fn sign(self) -> &'static Icon {
        match self {
            Self::Commit => &icons::COMMIT,
            Self::Push => &icons::UP,
            Self::PullRequest => &icons::PULL_REQUEST,
        }
    }

    /// What the session is asked for.
    const fn words(self) -> &'static str {
        match self {
            Self::Commit => "Commit the changes of this session, with a message that says what changed and why.",
            Self::Push => {
                "Commit the changes of this session, with a message that says what changed and why. Then push the branch."
            }
            Self::PullRequest => {
                "Open a pull request for the changes of this session. Commit and push first what is not yet, with a message that says what changed and why."
            }
        }
    }
}

impl Window {
    fn wish(&mut self, wish: Wish, tx: &mut Tx) {
        self.menu = None;
        if self.changed().is_empty() {
            return self.say(
                "Nothing to commit: this session has changed no file".to_owned(),
                false,
                tx,
            );
        }
        self.speak(wish.words().to_owned(), tx);
    }
}

/// The button, in a session whose project is under git.
pub fn commit(window: &Window, look: &Look) -> Option<El> {
    window.session()?;
    window.tale.branch.as_ref()?;
    let open = window.menu == Some(Menu::Commit);
    let all = button(Menu::Commit.opener(), "Commit", look)
        .child(icon(&icons::DOWN, 12.0).color(look.mut_))
        .fill(if open { look.fill2 } else { look.fill })
        .expanded(open)
        .has_popup(rune::HasPopup::Menu)
        .on_press(|window: &mut Window| window.open_menu(Menu::Commit));
    Some(all)
}

/// Its menu.
pub fn menu(window: &Window, look: &Look) -> El {
    let branch = window.tale.branch.as_deref().unwrap_or_default();
    let all = list("Commit", 240.0).child(heading(&format!("On {branch}"), look));
    Wish::ALL.into_iter().fold(all, |all, wish| {
        let one = item(format!("wish-{}", wish.name()), wish.name(), None, None, look)
            .on_press(move |window: &mut Window, tx: &mut Tx| window.wish(wish, tx));
        all.child(signed(wish.sign(), one, look))
    })
}
