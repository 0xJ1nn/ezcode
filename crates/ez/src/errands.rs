//! What a window does by itself beside showing sessions: asking about a key, and opening a page.

use std::process::{Command, Stdio};

use ez_protocol::{KeyCheck, UiUpdate};
use ez_tui::WindowUpdate;

use crate::link::Screen;
use ez_server::{Configured, try_key};

/// Asks the provider whether it takes the key, which is saved nowhere yet.
pub(crate) fn ask_about(provider: &str, key: &str, configured: &Configured) -> KeyCheck {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    match runtime {
        Ok(runtime) => runtime.block_on(try_key(provider, key, configured)),
        Err(error) => KeyCheck::Unknown(error.to_string()),
    }
}

/// Opens a page in the user's browser. False when there is none here.
pub(crate) fn opens(page: &str) -> bool {
    let (tool, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![page])
    } else if cfg!(windows) {
        ("rundll32.exe", vec!["url.dll,FileProtocolHandler", page])
    } else {
        ("xdg-open", vec![page])
    };
    let mut opener = Command::new(tool);
    opener
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // The browser can stay a child of the tool. The end of a terminal ends the whole group of ez.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut opener, 0);
    opener.status().is_ok_and(|status| status.success())
}

/// Opens a page in the user's browser, or says where it is when there is none here.
pub(crate) fn open_page(page: &str, screen: &Screen) {
    if !opens(page) {
        let _ = screen.send(WindowUpdate::Server(UiUpdate::Toast {
            text: "no browser opened here".to_owned(),
            sub: Some(page.to_owned()),
            error: true,
        }));
    }
}

#[cfg(test)]
mod tests {
    use ez_protocol::{Config, KeyCheck};

    use super::ask_about;
    use ez_server::Configured;

    #[test]
    fn a_key_is_not_sent_to_another_computer_in_the_clear() {
        let mut configured = Configured::new(&Config::default());
        configured.set_address("lab", "http://models.example/v1");
        let said = ask_about("lab", "sk-secret", &configured);
        assert!(
            matches!(&said, KeyCheck::Unknown(why) if why.contains("plain http") && !why.contains("sk-secret")),
            "{said:?}"
        );
    }
}
