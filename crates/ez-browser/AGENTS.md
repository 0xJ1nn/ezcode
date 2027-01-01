# ez-browser

Layer 4, the browser driver: an MCP server that lets a model use the Chrome or Chromium of this computer. `ez browser` starts it, and any other tool that speaks MCP can use it too.

## Belongs here

- `serve.rs`: the conversation with the client. `tools.rs`: what a model can ask for.
- `browser.rs`: opening, clicking, writing and keys. `reading.rs`: the page as text and as a picture. `tabs.rs`: what the browser tells by itself, such as new tabs, questions of a page and files it offers.
- `outline.rs` and `numbers.rs`: a page as text, the number of each thing on it, and which fields hold passwords.
- `pipe.rs` and `chrome.rs`: messages to the browser, and starting and ending it. `keeper_unix.rs` and `keeper_windows.rs` hold everything about that which differs between systems.

## Does not belong here

- Asking the user: `ez` asks before a call, like for every MCP server.
- Anything of `ez` itself. This crate depends on no other crate of the workspace.
- A browser of our own, or a library that brings one.

## Rules

- What stands in a password field never reaches the model: not as a value, and not where the page repeats it in its text. In a picture the field is covered. A field that held a password once counts from then on.
- An address is checked in `address.rs` and nowhere else. Scripts are refused, and pages from the disk need `--files`.
- The browser is reached over two pipes, never over a port. It gets an empty profile, and both are gone when the driver ends.
- The driver runs no script of its own in a page. Clicks and keys are real input events.
- Tests that need a browser end early where there is none, and say so.
