//! Where the browser comes back to after a sign-in: a port of this computer that answers one question.

use std::net::{Ipv4Addr, Ipv6Addr};

use reqwest::Url;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

use crate::tool::clean_description;

const PATH: &str = "/callback";
/// A browser that sends more than this before its question is none.
const MAX_REQUEST_BYTES: usize = 64 * 1024;

/// What the page of the sign-in answered.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The user agreed, and this code can be changed for a key once.
    Code {
        code: String,
        /// Who gave the code out, when the page says so.
        issuer: Option<String>,
    },
    /// Why there is no key.
    Refused(String),
}

/// The port, for as long as a sign-in takes.
pub(crate) struct Landing {
    port: u16,
    four: TcpListener,
    /// Some browsers read `localhost` as the newer kind of address.
    six: Option<TcpListener>,
}

impl Landing {
    /// Takes this port, or a free one.
    pub(crate) async fn open(port: Option<u16>) -> std::io::Result<Self> {
        let four = TcpListener::bind((Ipv4Addr::LOCALHOST, port.unwrap_or_default())).await?;
        let port = four.local_addr()?.port();
        let six = TcpListener::bind((Ipv6Addr::LOCALHOST, port)).await.ok();
        Ok(Self { port, four, six })
    }

    /// The address the browser is sent to in the end.
    pub(crate) fn address(&self) -> String {
        format!("http://localhost:{}{PATH}", self.port)
    }

    /// Waits for the browser. It opens connections it never uses, so each is read on its own. A question that does
    /// not know `state` comes from another page and is ignored.
    pub(crate) async fn wait(&self, state: &str) -> (Answer, Browser) {
        let mut open = JoinSet::new();
        loop {
            let six = async {
                match &self.six {
                    Some(six) => six.accept().await,
                    None => std::future::pending().await,
                }
            };
            let came = tokio::select! {
                came = self.four.accept() => came,
                came = six => came,
                Some(read) = open.join_next() => {
                    if let Ok(Some(found)) = read {
                        return found;
                    }
                    continue;
                }
            };
            if let Ok((stream, _)) = came {
                open.spawn(read(stream, state.to_owned()));
            }
        }
    }
}

/// The browser, which waits for a line to show.
pub(crate) struct Browser(TcpStream);

impl Browser {
    /// Shows this text, and nothing else.
    pub(crate) async fn show(self, text: &str) {
        self.answer("200 OK", text).await;
    }

    async fn answer(mut self, status: &str, text: &str) {
        let length = text.len();
        let page = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {length}\r\n\
             Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{text}"
        );
        // The sign-in counts whether or not the browser still reads.
        let _ = self.0.write_all(page.as_bytes()).await;
        let _ = self.0.shutdown().await;
    }
}

async fn read(mut stream: TcpStream, state: String) -> Option<(Answer, Browser)> {
    let mut head = Vec::new();
    while !head.windows(4).any(|end| end == b"\r\n\r\n") {
        if head.len() > MAX_REQUEST_BYTES || stream.read_buf(&mut head).await.ok()? == 0 {
            return None;
        }
    }
    let browser = Browser(stream);
    let head = String::from_utf8_lossy(&head);
    let asked = head.strip_prefix("GET ").and_then(|rest| rest.split(' ').next());
    let query = asked
        .and_then(|asked| asked.strip_prefix(PATH))
        .and_then(|rest| rest.strip_prefix('?'));
    let Some(answer) = query.and_then(|query| answer_in(query, &state)) else {
        browser.answer("404 Not Found", "There is nothing here.").await;
        return None;
    };
    Some((answer, browser))
}

/// Reads the answer in the part of an address behind the `?`. Nothing when it belongs to another sign-in.
pub(crate) fn answer_in(query: &str, state: &str) -> Option<Answer> {
    let address = Url::parse(&format!("http://localhost/?{query}")).ok()?;
    let of = |wanted: &str| {
        let mut pairs = address.query_pairs();
        pairs
            .find(|(name, _)| name == wanted)
            .map(|(_, value)| value.into_owned())
    };
    if of("state")? != state {
        return None;
    }
    if let Some(code) = of("code") {
        let issuer = of("iss");
        return Some(Answer::Code { code, issuer });
    }
    let error = of("error")?;
    let why = match of("error_description") {
        Some(why) => format!("{why} ({error})"),
        None => error,
    };
    Some(Answer::Refused(clean_description(&why)))
}

#[cfg(test)]
mod tests {
    use super::{Answer, answer_in};

    #[test]
    fn only_an_answer_to_this_sign_in_counts() {
        let code = Answer::Code {
            code: "a b".to_owned(),
            issuer: Some("https://a.example".to_owned()),
        };
        assert_eq!(
            answer_in("code=a%20b&state=s1&iss=https%3A%2F%2Fa.example", "s1"),
            Some(code)
        );
        assert_eq!(answer_in("code=a&state=s2", "s1"), None);
        assert_eq!(answer_in("error=access_denied", "s1"), None);
        assert_eq!(
            answer_in(
                "error=access_denied&error_description=You+%1B%5B2Jsaid+no&state=s1",
                "s1"
            ),
            Some(Answer::Refused("You [2Jsaid no (access_denied)".to_owned()))
        );
    }
}
