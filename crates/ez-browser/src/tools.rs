//! What a model can ask for, and how a browser does it.

use std::path::PathBuf;
use std::time::Duration;

use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::address::{self, Files};
use crate::browser::Browser;
use crate::chrome;
use crate::keys::Key;
use crate::pipe::BrowserError;

/// How the user started the driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The browser to use. The first Chrome or Chromium in the usual places when there is none.
    pub program: Option<PathBuf>,
    /// How long a page may give no sign of life. For ever when there is none.
    pub time: Option<Duration>,
    /// Whether pages from the disk may be opened.
    pub files: Files,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Open {
    /// A whole address, such as https://example.com or http://localhost:3000.
    url: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Click {
    /// The number in front of it when the page was read last.
    node: u64,
    /// Answer yes when the page asks to confirm. Without it the answer is no.
    #[serde(default)]
    yes: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Write {
    /// The number in front of the field or list when the page was read last.
    node: u64,
    /// The new text, or the words of a choice. Empty to clear a field.
    text: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Press {
    key: Key,
    /// Answer yes when the page asks to confirm. Without it the answer is no.
    #[serde(default)]
    yes: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct TurnTo {
    /// The number of the tab.
    number: u64,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Nothing {}

/// The answer to a call.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Said {
    Text(String),
    /// PNG in base64.
    Picture(String),
}

/// Every tool, as MCP lists them.
pub(crate) fn list() -> Value {
    let tool = |name: &str, about: &str, input: schemars::Schema, looks: bool| {
        json!({
            "name": name,
            "description": about,
            "inputSchema": input,
            "annotations": { "readOnlyHint": looks, "openWorldHint": true },
        })
    };
    let nothing = || schemars::schema_for!(Nothing);
    json!([
        tool(
            "open",
            "Open an address in the browser and read the page.",
            schemars::schema_for!(Open),
            false
        ),
        tool(
            "read",
            "Read the page: a number, a role, a name and a value for each thing on it.",
            nothing(),
            true
        ),
        tool(
            "click",
            "Click on something with the mouse, then read the page.",
            schemars::schema_for!(Click),
            false
        ),
        tool(
            "write",
            "Put text into a field in place of what stands there, or pick a choice of a list. Then read the page.",
            schemars::schema_for!(Write),
            false
        ),
        tool(
            "press",
            "Press a key where the page has its focus, then read the page. PageDown and End load more of long pages.",
            schemars::schema_for!(Press),
            false
        ),
        tool(
            "tab",
            "Go to another open tab and read it.",
            schemars::schema_for!(TurnTo),
            true
        ),
        tool("picture", "Take a picture of what the page shows.", nothing(), true),
    ])
}

/// The browser, started with the first call that needs it.
#[derive(Debug)]
pub(crate) struct Driver {
    options: Options,
    browser: Option<Browser>,
}

impl Driver {
    pub(crate) fn new(options: Options) -> Self {
        Self { options, browser: None }
    }

    /// Does one call. The error is for the model.
    pub(crate) async fn call(&mut self, name: &str, input: Value) -> Result<Said, String> {
        let done = self.act(name, input).await;
        match &done {
            Err(Problem::Browser(BrowserError::Closed)) => self.end().await,
            Err(Problem::Browser(BrowserError::Late(_))) => {
                if let Some(browser) = &mut self.browser
                    && browser.give_up().await.is_err()
                {
                    self.end().await;
                }
            }
            _ => {}
        }
        done.map_err(|problem| match problem {
            Problem::Browser(error) => error.to_string(),
            Problem::Call(why) => why,
        })
    }

    async fn act(&mut self, name: &str, input: Value) -> Result<Said, Problem> {
        // What is wrong with a call is said before a browser starts.
        let step = match name {
            "open" => Step::Open(address::check(&read::<Open>(input)?.url, self.options.files)?),
            "read" => Step::Read,
            "click" => Step::Click(read(input)?),
            "write" => Step::Write(read(input)?),
            "press" => Step::Press(read(input)?),
            "tab" => Step::Tab(read::<TurnTo>(input)?.number),
            "picture" => Step::Picture,
            other => return Err(Problem::Call(format!("there is no tool {other}"))),
        };
        let browser = match &mut self.browser {
            Some(browser) => browser,
            None => {
                let program = chrome::find(self.options.program.as_deref())?;
                self.browser.insert(Browser::start(&program, self.options.time).await?)
            }
        };
        // A call that was taken back can have left its yes behind.
        browser.tabs().says_yes = false;
        match step {
            Step::Open(address) => browser.open(&address).await?,
            Step::Read => {}
            Step::Click(Click { node, yes }) => browser.click(node, yes).await?,
            Step::Write(Write { node, text }) => browser.write(node, &text).await?,
            Step::Press(Press { key, yes }) => browser.press(key, yes).await?,
            Step::Tab(number) => browser.turn_to(number).await?,
            Step::Picture => return Ok(Said::Picture(browser.picture().await?)),
        }
        Ok(Said::Text(browser.read().await?))
    }

    /// Ends the browser, if one runs.
    pub(crate) async fn end(&mut self) {
        if let Some(browser) = self.browser.take() {
            browser.end().await;
        }
    }
}

enum Step {
    Open(String),
    Read,
    Click(Click),
    Write(Write),
    Press(Press),
    Tab(u64),
    Picture,
}

enum Problem {
    Browser(BrowserError),
    Call(String),
}

impl From<BrowserError> for Problem {
    fn from(error: BrowserError) -> Self {
        Self::Browser(error)
    }
}

impl From<String> for Problem {
    fn from(why: String) -> Self {
        Self::Call(why)
    }
}

fn read<T: DeserializeOwned>(input: Value) -> Result<T, String> {
    serde_json::from_value(input).map_err(|error| format!("the call does not fit: {error}"))
}
