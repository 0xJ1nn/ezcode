# Changelog

User-facing changes in each ezCODE release, newest first. Each PR with a change
users will notice adds its line under Unreleased; at release the section gets the
version and date, and its text becomes the GitHub release notes.

## Unreleased

- Added opt-in remote WebSocket pairing in `ez-server` (off by default) with `ez pair`, `ez pair list`, and `ez pair revoke <id>` commands for single-use `ezcode://pair` URIs and immediate live device revocation.
- Wired `ez-crew`, `ez-looks`, and `ez-widgets` live through `ez-server` into `ezcode-desktop` for crew members, look packs in Appearance, and declarative side-panel widgets with session auto-selection.

## 0.2.0

Connected, faster and cleaner: MCP servers, hooks, skills, Plan mode, code checks with language servers, browser use, the Linux sandbox, editor support through ACP, parallel tool execution, ChatGPT OAuth sign-in, and a refreshed Soft Glass terminal interface.

- Shift+Enter starts a new line in terminals that support the kitty keyboard protocol; `ez` now turns that protocol on and restores it when the screen closes. Ctrl+J still starts a new line in every terminal. (#547)
- `ez doctor` escapes control characters from configuration errors in its output, so a project config file cannot inject terminal sequences. (#586)
- Fixed provider visibility in `/models`, `ez doctor`, and `ez acp`: built-in providers (including Vercel AI Gateway, Mistral, Groq, xAI, and local runners) now sort ahead of extra catalog entries, derived and sibling/token env keys (`VERCEL_API_KEY`, `OPENCODE_GO_API_KEY`, `HF_TOKEN`, `PERPLEXITY_API_KEY` for `perplexity-agent`, etc.) are detected, and duplicate (`gemini`), stale `local.json`, and 0-model deprecated catalog providers are hidden unless explicitly configured. (#543)
- `-C`/`--cwd` now applies to `ez mcp`, `ez hooks`, `ez skills`, and `ez acp --setup`; global flags (including `--no-browser` before `mcp login`) work before `login`, `logout`, `acp`, and `browser`; `ez --help` and `ez setup --help` list `login`/`logout`, `--yes` commands, and the current setup steps; and the docs list `alt+y` and `alt+g`. (#575, #576, #578, #585)
- Fixed TUI narrow-window rendering, layout, input, mouse, and dialog bugs: prevented `Ticker` thinking panics at narrow widths and expanded finished `Ticker` thoughts, bounded `Framed` headers and `Labels` bottom bar to the reading column, preserved historical turn mode/model and wall-clock tool timestamps, fixed wide-character user timestamps and clipped `Find` matches, blocked toast click-through, added clickable quit close and retry chips, renamed the `a` approval chip to `this turn`, scrolled Setup on short windows, fixed `Ctrl+O` in Verbose mode, isolated Find keys from the prompt, protected unsent drafts on tab close, enabled Home approvals and `Esc` stop, fixed `@file` completion and paste/history loading, marked accepted plans busy, ignored non-left clicks, scoped Settings permissions to new sessions, updated the `shift+tab` footer hint and hidden-lines placement, fixed `Sessions`/`Help`/`Settings`/`Connect` edge cases, routed pasted images to their requesting session, preserved dialog filters across global shortcuts, and expanded Help shortcuts. (#549–#566, #568–#574, #577, #579–#584)

- Connect MCP servers. Name one under `mcp` in your config, or use the `.mcp.json` a project brings. `ez mcp` lists them with what each is doing. (#376)
- The server of a project starts only after `ez mcp allow <name>`, which shows how it is reached and what tools it has. When the server or one of its tools changes, `ez` asks again before it is used. (#376)
- A server that fails, hangs or sends too much stops alone: the turn goes on without it, and one line says why. The limits are under `guests` in your config, and `null` switches one off. (#376)
- Run commands of your own at fixed moments: when a session starts, before and after a tool, and before a turn ends. Name them under `hooks` in your config, in the shape other coding tools use. A hook can refuse a call, have you asked first, tell the model something, or keep a turn going until the tests pass. It cannot allow what your permissions do not. (#384)
- The hooks of a project run only after `ez hooks allow`, which shows what they run. `ez` asks again when they change. (#384)
- Choose who answers web searches with `web_search` in your config: Exa as before, Parallel, or your own SearXNG server. The answer names the service. (#386)
- A Markdown file in `.ez/commands` of a project, or in `commands` beside your config, is a command of your own: `review.md` is `/review`. (#387)
- `ez -p "/name"` opens the skill or command of that name, as the prompt of the app does. (#387)
- `ez skills add owner/repo` installs skills from a git repository, after showing their files and the commit. `ez skills update` shows the difference and asks, `ez skills remove` deletes one, and `ez skills` lists all. (#389)
- `ez browser` lets a model use the Chrome or Chromium of your computer: open pages, read them, click, write, press keys and take pictures. It is an MCP server, so other tools can use it too. Passwords on a page are not shown to the model. (#393, #417)
- The model sees the pictures an MCP server answers with, when it can read images. (#394)
- With `"lsp": true` in your config, the model reads the errors a language server finds in the code it just changed, together with the result of its edit. `ez` uses the servers on your computer, knows seven of them, and takes others by name. They run in the sandbox where there is one. (#414)
- On Linux with `bubblewrap` installed, commands run in a sandbox as on macOS, and Build no longer asks before each one. The docs explain how to allow it on Ubuntu and what differs from macOS. (#421)
- Name other models for some of the work under `models` in your config: `summary` sums up long conversations, `check` checks risky steps in Auto, and `fallback` lists who goes on with a turn when the chosen model does not answer. A line says which one stepped in and why. (#427)
- Sign in to MCP servers in the browser with `ez mcp login <name>`. The key is kept in your keychain, renewed when it runs out, and sent only to that server. `ez mcp logout <name>` deletes it and asks the server to end it. (#433)
- Many MCP tools no longer fill what a model can hold. When their definitions would take more than 5 percent of it, `ez` sends their names, and the model looks a tool up when it needs one. `guests.share` in your config changes the percentage. (#444)
- Plan mode: `ez` reads, searches and asks, changes nothing, and shows a plan with its steps, their files and the check. Build it in Build or Auto, edit it as text, answer it, or put it away. Go there with `shift+tab`, `/plan` or `--mode plan`. (#449)
- `third-party.md` in a release lists every library in the program, with its license and notices. (#404)
- A desktop app, `ezcode-desktop`: a native window onto your sessions, the same ones as in the terminal. Start a session in a project, follow its steps, answer its questions, and choose the mode, the model and the effort. (#378)
- The desktop window has an Appearance sheet: five themes, seven backgrounds, three accents, spacing, corners and zoom. The window keeps your choice in `~/.local/state/ezcode/window.json`. (#397)
- Search in the desktop window: Command K finds a session by its name or project, and the commands of the window, such as a theme. (#399)
- A desktop window opened from the Dock or the Finder finds the same tools and keys as a terminal: it asks your login shell for them. (#400)
- The desktop window as a macOS app: `scripts/desktop.sh` builds `ezCODE.app` with the `ez` that runs its sessions. (#401)
- The desktop window has a side panel with four cards: what happens now, the files that changed, what is to be done, and how full the model's context is. Command full stop opens and closes it. Each card can be moved, and two of them can be made smaller. (#416)
- Read what changed in a file in the desktop window: click it in the conversation or in the side panel, and the panel shows its lines added and removed. (#419)
- A Commit button in the desktop window: commit, commit and push, or open a pull request. The session writes the message and does it, as with `/commit`. (#422)
- The desktop conversation shows code with its file or language and a button that copies it, tables on their own sheet, and the reason why a step failed. (#445)
- `session.error` in `ez`'s JSON output says the `cause` when it is known: `key`, `plan` or `no_answer`. (#448)
- When a provider refuses the key, has no quota left or does not answer, the desktop conversation shows a card that says so, with its own words and a way on. (#451)
- Connect a provider in the desktop window: pick it from the list, paste a key, and it is asked whether the key works before it goes into your keychain. Any server that speaks the OpenAI format can be added by its address. (#453)
- While a provider is busy, the desktop window counts down to the next try, and Try now ends the wait. (#454)
- The side panel of the desktop window shows the files of the project. A file the session changed shows what changed, any other opens in your text editor. (#455)
- Choose the cards of the desktop window's side panel: the plus shows all of them, to add or remove. A new one holds a note. (#456)
- A card in the desktop window looks back at the commits of the branch: how many a day, and the last ones by name. (#459)
- Plan mode in the desktop window: the plan stands in the conversation as a card. Build it in Build or Auto, change, add or remove its steps, or put it away with `esc` and show it again. Once accepted it folds to one line that shows how far it is. (#466)
- A Spend card in the desktop side panel: what the session costs, the cost of each of the last seven days, and today's sum. A model without a known price is never counted as free. (#469)
- In the desktop window, what you read stays where it is: a session opens at its end at once, a message that was waiting keeps its row, and after the server starts again the side panel and the steps you closed are as you left them. (#497)
- The desktop window stays smooth while a long answer is written: only the part in view is laid out, and what other sessions write no longer draws it again. (#511)
- The home page shows the monthly sponsorship goal, and the bar moves while the page is open. (#527)
- The website, the docs and the install scripts are now at [ezcodeoss.dev](https://ezcodeoss.dev). (#489)
- After an update, the next background server starts even when the one before it has only just ended. (#467)
- A command that `ez` runs sees `AI_AGENT=ezcode`, so that a program can tell who runs it. (#502)
- `ez -i "<message>"` opens the app and sends the message, so that a launcher, an editor or a script can start a task in it. (#501)
- `ez acp` works in editors that speak the Agent Client Protocol, such as Zed and JetBrains IDEs. Sessions go on when the editor closes, and can be opened in the terminal. When started directly in an interactive terminal, it prints setup instructions instead of waiting on stdin. (#504, #538)
- Faster turns: safe read-only tools execute in parallel, `shell` supports background jobs (`background`, `wait_ms`, `persistent`) managed with the `jobs` tool, `edit` tolerates unambiguous trailing-whitespace differences and reports closest lines on mismatch, a repeat-call guard nudges on loops and pauses interactively without imposing a hard step cap, proactive compaction prewarms summaries in the background, and OpenAI Responses requests send a stable `prompt_cache_key`. (#530)
- Sign in with a ChatGPT account via OAuth 2.0 PKCE (`ez login openai` or `^l` inside `/models`), refresh the live catalog with `^r` in `/models`, and sign in to Google with `ez login google` (API key or OAuth bearer token). OAuth-connected providers appear in `ez doctor`, `/models`, and `ez acp`. (#531, #538, #539)
- Cleaner active chat transcript: consecutive tool calls now collapse into a single summary line showing the tool call count until clicked or expanded with `^o` (`/verbose`). Added `transcript` (`compact`, `detailed`, `verbose`) and thinking display modes (`hidden`, `compact`, `fading`, `ticker`, `framed`, `full`) in Settings, `config.jsonc`, `/tools`, and `/thinking`. (#533)
- Refreshed Soft Glass terminal interface with a unified centered reading column, roomy pill tabs (`+ new`), borderless prompt card with inner mode pill and hints, shaded code cards, tinted metadata strip with live and final `tok/s` plus `copy · retry · fork`, and a balanced bottom bar with a hairline context and cost meter. (#542)

## 0.1.0

The first release of ezCODE, an open-source AI coding CLI for macOS, Linux and Windows. One native Rust program with a full terminal app.

```sh
npm install -g ezcode-cli
```

The [installation guide](https://ezcodeoss.dev/docs/#install) has the other ways: a script for macOS and Linux, and one for PowerShell.

- **A task in every tab.** Run several sessions side by side, each with its own queue.
- **Review every change.** `/diff` goes through the changes file by file.
- **Rewind files and chat together,** including what a command changed.
- **Steer a running task,** or quit and let it finish in the background.
- **Your key, your provider.** Hosted models with your own API key, or local ones in Ollama and LM Studio. No account and no telemetry.

Good to know: commands run in a sandbox on macOS only. On Linux and Windows, Build mode asks before each command. The Windows program is not signed yet, so Windows may warn about it. Claude and ChatGPT subscriptions are not supported.

The [docs](https://ezcodeoss.dev/docs/) explain everything below.

### Models

- Models from the live list carry their own endpoint and API format when the list overrides the provider's, so one provider can route Anthropic, Gemini, Responses, Chat and Mistral models to the right place. Configured `base_url` and `format` still win. (#295)
- Deprecated models and OpenCode's free-tier models, which other clients cannot use, are left out of the picker; a typed `provider/model` still works. (#295)
- Providers read their documented environment variables for keys, such as `TOGETHER_API_KEY`, `AI_GATEWAY_API_KEY`, `FIREWORKS_API_KEY`, `OPENCODE_API_KEY`, `ZHIPU_API_KEY`, `DASHSCOPE_API_KEY` and Google's `GOOGLE_API_KEY`, `GOOGLE_GENERATIVE_AI_API_KEY` or `GEMINI_API_KEY`, while a configured `key_env` still wins. (#295)
- Model discovery from a configured server uses its API format and auth headers, lists Anthropic and Gemini models with their paths and response shapes, and skips Bedrock; a failed list refresh keeps the old catalog and waits before retrying. (#295)
- The saved model list moves to `catalog-7.json`, so an older cached list with removed models is fetched again.
- Match each provider's request and reply format: reasoning and effort fields, output-limit fields, stream usage, developer role, tool-call ids, reasoning replay, Gemini stop reasons and Responses completion output all map to what the provider expects. Amazon Bedrock uses a bearer token only, not AWS SigV4. (#296)
- Every tool schema declares a top-level object type and flattens action choices into an enum, so providers that validate function parameters accept action-based tools such as git and web. (#303, #305)
- Every provider request identifies ezCODE in its `User-Agent` and carries the provider's documented app attribution and conversation headers. OpenCode and other session-aware providers receive a stable header per conversation, so OpenCode Go accepts your requests and prompt caches stay on one backend.
- Use Anthropic, OpenAI, Google, Mistral, DeepSeek, OpenRouter or Amazon Bedrock with your own API key, which `ez` keeps in the system keychain. (#114, #132, #225, #226)
- While the system's keychain waits for its password, `ez` says what it waits for, and escape stops the turn and gives your message back. Local models do not ask the keychain. (#265)
- A keychain error is reported instead of looking like a missing key, and a key that failed to save is not treated as stored.
- Use local models from Ollama and LM Studio, or any server that speaks the OpenAI chat format. (#91, #207)
- Change the model during a session, and set how hard it thinks with `/effort`. (#132)
- The prompt box shows how hard the model thinks and which provider it comes from, on every page. Click the effort for the next level, and the provider for the list of models. (#314)
- See tokens, cache, cost and how full the context is, from the numbers the provider reports. (#106, #176)
- A hosted model has ten minutes to begin a reply and an hour in all. A local model has 30 minutes to begin and no total limit. A reply that then stays silent for five minutes ends with an error you can retry, and a refusal is read for at most 30 seconds and 64 KiB.
- When a strict Chat server refuses an optional field, such as stream usage or reasoning controls, `ez` tries once more without it.
- A model known not to call tools is sent no tool schemas.
- A provider's `Retry-After` header sets how long `ez` waits before trying again, within the bounded retries. Usage, plan, subscription, quota, credit, balance and billing limits end the turn as a permanent plan or quota problem instead of retrying, including HTTP 402 and quota-worded 403 refusals.
- Reasoning fields are replayed only to routes that accept them, and zero limits in the model list are treated as unknown instead of sending a zero-token cap.
- Tokens written to a provider's prompt cache are counted and priced.
- A provider's refusal message redacts the key and shortened forms of it, such as `sk-ab...12`.
- `context_window` in your configuration takes precedence over the model list, so a local or custom model reports the context you set. The screen and compaction use the same number, also for a per-model provider limit.
- On the key entry screen, keys go only into the key field: ctrl+u clears, ctrl+w deletes a word, pasting drops line breaks, and escape or ctrl+c closes the form without saving.
- `ez` asks the server you set with `base_url` which models it has, and `/models` lists them.
- Configure any provider under `providers` in `config.jsonc` with its address, API format, key variable and model limits. A project cannot set `providers`, and a key written in the file is refused with the way to add one. (#91)
- Local providers take no key, and ez refuses to send a key over plain http to another host. A missing address says where to set one, and provider names give usable environment variable names such as `OPENDESIGN_API_KEY`. (#91)
- `--base-url` and `--key-env` set one run's provider address and key variable; `--api-key` is refused because arguments are visible to other programs. (#91)
- `/models` is one list: the models of every connected provider, newest first, with context and price, and below them every provider to connect. A key is added right in the list, and the provider is asked whether it works before it is saved. Typing searches models and providers together. (#91, #341)
- Type `provider/model` to use a model that is not listed. (#91)
- Picking a model returns to the screen the picker was opened from. Home becomes a session when the first message is sent.
- The model list follows upstream while `ez` is open: it asks for changes every 15 minutes, and models that are gone upstream leave the list. A list that changes while the picker is open does not move the pick.
- `/login` lists every provider and local server alphabetically with a search field, marks saved keys and local servers that need none, and takes `another server…` for a name, address and optional key. It saves the address under `providers.<name>.base_url`, puts the key in the keychain, and asks the server for its models. A provider without a known address asks for it first.
- A keychain that cannot start dbus-launch is reported like a missing keyring, without the launcher's raw error text.
- A `key_env` that is not a valid environment variable name is refused, without repeating its value.
- `--base-url` and `--key-env` also apply to the provider of a resumed session's model, and `--model` switches the model of a session resumed in the terminal UI.
- `--model` accepts a bare model id that keeps the configured provider, and refuses an empty provider or model part.
- `/effort` leaves the setting unchanged and says so when the model has no effort levels, and switches a model that only turns thinking on and off between off and the default level. Before the list of models has loaded, it changes the level.
- `--effort` with `-p` says on standard error when the model has no effort levels or takes another level.

### Sessions

- Work in several sessions at once, one per tab, each with its own queue and draft. (#94)
- Write while a turn runs: queue the message, steer the next step, or stop the step first. (#103)
- Attach images with `@`, by dragging a file into the terminal, or from the clipboard with ctrl+v. (#197)
- Find text in a session with ctrl+f, run your own commands with `!`, and see the model's to-do list beside the conversation. (#89, #95, #109)
- Every session is saved on your computer. Resume, fork or delete one from `/sessions`. (#94, #176)
- When you quit during a turn, choose whether it continues in the background or stops. The next `ez` in the project shows the result. Two terminals can show one session. (#138, #193)
- On Windows, the background server listens on a local loopback port with a token in the private server folder, so turns continue after the window closes and two windows share a session. (#327)
- When the background server stops or a newer one takes over, every window hears of it at once, also while a provider does not answer. On Windows, its commands open no console windows.
- `ez` compacts a long conversation before it fills the model's context, and the turn continues. `/compact` does it at any time. (#92, #195)
- `ez` keeps your newest prompt word for word when it compacts, even if that prompt alone is longer than the space kept for recent messages. After compacting, the context bar and `/context` count the summary, and `/context` lists its tokens as `summary`.
- Rewind opens on the current session and waits for you to pick an earlier turn; afterwards, usage, cost, context and the to-do list match the turns that remain. (#420)
- Up and Down through prompt history keep an unsent draft and bring it back past the newest entry; editing or sending a recalled prompt ends the recall.
- On screens that hide the prompt, such as `/login` and `/settings`, keys no longer change what you were writing.
- On Home, the arrow keys stop at the last session shown.
- A damaged session log says which file and line cannot be read instead of opening as an empty session; an incomplete last line from a crash is skipped. Nothing is added to a log that cannot be read.
- The next message in a session repairs a half-written last line in its log, and concurrent saves no longer glue events together.
- A session that cannot be opened says why, keeps its waiting messages and gives back what you wrote.
- Forking a session refuses itself or an existing session, and a failed fork leaves no new session behind.
- The session list picks up a log that was replaced in place.
- Move between session tabs with `alt+right` and `alt+left`, wrapping around, and close a tab with `alt+w`. These are in the list on ctrl+p too; a tab that is still working is not closed.
- Work the queue from the keyboard: `alt+q` focuses it when the prompt is empty, the arrow keys pick a message, and `s`, `n`, `e` and `x` steer, steer now, edit or drop it.
- `/commit` says there is nothing to commit when the session has not changed any files.
- Session list summaries read saved logs whose JSON fields are separated by spaces.
- `max_output` of a model in the config also counts when `ez` works out how much room to leave for a reply before it compacts.
- With one session open in two windows, a message that could not be sent and its key question go to the window that sent it.
- Resuming after a crash in the middle of a tool call and trying again keeps each reply and its tool result in order.

### Changes to your files

- Review every change in one or two columns with `/diff`, send a file back with a note, and have the changes committed with `/commit`. (#95)
- Rewind to any message with escape twice: the conversation goes back, and so do the files, also those that a command changed. It works after a restart, and leaves alone what another tab changed and any file that something else changed since. (#92, #154, #160, #247, #248)
- If a rewind cannot put a file back, it keeps the checkpoints, names the files it could not restore, and lets you try again.
- A project opened through a symlink or `..` tracks one file under one path, whether a tool or a command changed it.
- A link to a file in the project shares that file's checkpoint, so writing through the link and the file itself rewinds as one change.
- Rewind after a restart counts only messages that began a turn, so a note that steers a running turn does not shift where you go back to.
- Rewind counts a file changed by someone else while a command runs as that command's change, lists every file before restoring anything, and cannot take back a command that was running when ez itself was killed.
- Starting `ez` in your home folder, a filesystem root, or a parent of your home folder no longer snapshots it with the shadow git repository. Shadow snapshots also exclude the shadow folder itself, skip folders with more than 100,000 entries, bound each git call with a 15-second timeout, run path filtering off the async runtime, age out unfinished stores, and stop immediately when you press escape.

### Permissions

- `shell` and `git` commands no longer receive API keys, tokens or passwords from the environment `ez` was started in.
- Four modes: Ask, Build, Auto and Bypass. Build edits the project and runs commands in a sandbox without asking. Auto never asks and has the model check risky steps. Bypass has neither sandbox nor checks. (#100, #150)
- On macOS, a command in the sandbox can change only the project, temporary folders and its own cache, and cannot open your keychain, folders with keys such as `~/.ssh`, or files such as `.env`. In Build, `ez` asks before a command reaches a new site. There is no sandbox on Linux or Windows yet, so Build asks before each command there. (#150, #152)
- Allow and deny rules for commands, files and web addresses. A deny rule holds in every mode, also when the command is wrapped in another one. (#93, #120, #121)
- A project's own configuration can ask for more care. It cannot allow commands, loosen the mode or set the address of a provider. (#85)
- After a turn has read a web page, allow rules stop covering commands and pages until your next message. (#123)
- Commands in the sandbox can reach a site by its IPv6 address, with or without a port.
- A project's `.ez/config.jsonc` is found from the folder where you start `ez` up to the repository root, with `.git` as a folder or file marking the top; outside a repository only the current folder is checked.
- Editing or writing a file with secrets asks first in Build and Auto, as reading one does.
- More files count as secrets, including `.git-credentials`, `.npmrc`, `.pypirc`, `.envrc`, `.cargo/credentials.toml` and git `config` files; builds keep reading them, and search passes them over.
- Editing or writing an instruction file such as `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.cursorrules` or `.github/copilot-instructions.md` asks first in Build and Auto.
- Deny rules find commands behind quotes, wrappers and scripts given to a shell. A command that leaves open what it runs, as with a variable or text piped into a shell, is refused when a deny rule may cover it, and the model is asked to write it out.
- `ez import` skips command files or destinations that lead outside a project or hold secrets; links in the home folder stay allowed unless they lead to secrets.
- Rewind records no change for a write outside the project and does not block on a folder, pipe or device in the project.
- A web call that ends in an error still ends what the rules allow until the next message.
- Hidden or reordering characters from replies, tool output and diffs no longer reach the terminal.
- Commands in the sandbox cannot open files that hold secrets, such as `.env`, `.netrc` and SSH keys. Templates such as `.env.example` and files an allow rule names stay readable. (#276)
- A project's configuration can lower the permission mode, not raise it.
- On Windows, permission rules compare paths with either slash and without case, and treat a trailing dot, an alternate data stream or a short name as the same file. (#318)
- On Windows, settings, sessions, the model list and instruction files are found under the user profile when `HOME` is not set. (#320)
- On Windows, saved provider keys are stored in Windows Credential Manager. (#319)
- On Windows, copying text and pasting images use the system clipboard, links open in the default browser, and the clock uses the local time zone. (#321)
- On Windows, commands run in PowerShell and deny rules follow PowerShell syntax, aliases, wrappers, variables and case. (#325)
- On Windows, letters of every script arrive whole in what a command prints and in what you copy, `>` writes UTF-8 instead of UTF-16, a failed program is reported with its own exit code, and long output is shortened for the model as on other systems.

### Tools

- `web` fetches public internet addresses only: loopback, local network and cloud metadata addresses are refused.
- Looking at a repository with `git` stops after two minutes instead of waiting forever. A commit runs until its hooks end.
- The model reads, searches, edits and writes files, runs commands, uses git, reads web pages and searches the web. Searches go to Exa and need no account. (#74, #236)
- Skills in the open Agent Skills format work, also those you have for Claude Code, opencode and Cursor. (#156, #205)
- `ez` reads `AGENTS.md`, `CLAUDE.md` and the instruction files of Gemini CLI, Codex, opencode, Cursor and GitHub Copilot. (#121, #146, #205)
- `ez import` turns the slash commands of Claude Code, Codex, opencode and Cursor into skills. (#206)
- A command in the sandbox no longer runs when its network proxy cannot start; the tool reports the failure instead.
- Stopping a git operation also ends its hooks and the processes they started.
- Web pages whose content type names HTML in capital letters are converted to Markdown, and search replies whose event data spans several lines are read whole.
- The note on shortened command output counts the lines that were left out correctly.
- Skills marked `disable-model-invocation: true` are only for you: the model is not told about them, and the `skill` tool does not open them for it.
- The `skill` tool stops when you stop a turn, refuses a `SKILL.md` over 10 MB, and leaves out files your rules close.
- A linked instruction file such as `AGENTS.md` is read only when its link leads to another instruction or Markdown file inside the project.

### The terminal

- A full-screen interface with mouse support, in dark, light, mono and your terminal's own 16 colours. (#170, #172, #176, #252)
- Home and a new session show one of four moving pictures, picked at random each time you open `ez`: a black hole, the prompt sign filled with code, a starship or a ringed planet. It is drawn as large as the window allows and in the colours of your look. With `motion` set to `calm` or `off` it stands still. In a window under 34 rows, Home lists three sessions instead of six.
- Tabs, the bottom bar, tokens, tool calls and thinking each come in several styles, in `/settings`. (#164)
- Replies and questions carry no name while a session has one member. (#253)
- A native program of about 11 MB on Apple silicon and 13 MB on Intel Macs. It uses 35 MB of memory with its background server, and less than 1% of a CPU while it waits. (#166, #168, #228)
- The list of models takes less memory in `ez` and in its background server. (#311)
- What you copy stays on the clipboard after you close the terminal, on X11 too. (#267)
- On Windows, pasting an image from the clipboard with ctrl+v saves it and adds its path to the prompt. (#336)
- Wide characters such as CJK text and emoji line up correctly in tabs, titles, buttons, fields and bars.
- `/help`, on ctrl+p, `?` or F1, has every command and key in one list to search and run from. (#341)
- The session fills the window without a frame or side panels. The plan, changed files, context, cache and cost stand in one line under the prompt, which is wider and has room for two lines. (#341)
- `/usage` and `/context` are one page, the setup check stands below the settings, and `/diff` shows all changed files in one scroll. (#341)
- Session tabs are larger, and a click anywhere on a tab opens it. (#341)
- Things move to their place instead of jumping: the conversation and lists when they scroll, the light on the open tab, dialogs and messages when they open, and the prompt when the first message is sent. Replies are written out evenly. Nothing is drawn while nothing changes, and the `motion` setting `off` turns it all off. (#341)
- Closing an overlay opened from Home returns to Home, and one opened from a session returns to the session.
- A toast clears its whole box.
- Monochrome context and usage bars draw a distinct track, and an empty new session no longer mentions resuming.
- Turning mouse support on or off in `/settings` takes effect right away, also after `--no-mouse`, and the terminal leaves mouse reporting off on exit.
- The object in setup is drawn sharp and shaded, and fits the room the window has at any size.
- The wheel moves the pick in lists with a search field.
- The wheel no longer scrolls a session that has no conversation yet.
- Setup is one page: the look, the model and what `ez` may do without asking. A change counts as soon as it is made. (#341)
- Setup finds keys in your environment and local servers by itself. It asks the provider whether a key works before saving it, says so when it is refused, and opens the provider's page about keys with ctrl+o.
- The first run opens setup, and Home when it ends or you leave it. While nothing is connected, `ez` starts with setup at the model. `/setup` returns to where you were.
- The header error badge now says "error", has its own click area beside "needs you", and opens login only for a missing-key error.
- Help shows shift+tab only beside cycle mode, and describes ctrl+c clearing the prompt, stopping a turn, or pressing twice to leave.
- Escape steps back through screens opened from a session one at a time, such as help opened from usage.
- Replies in Chinese, Japanese or Korean, and replies with emoji, wrap by terminal cell so nothing runs past the pane or is lost in prose, lists, tables or code.
- An empty new session still shows the tab strip while other sessions are open.
- A tab strip that does not fit always draws the current tab, marked and closable, and counts the hidden ones.
- Every dialog shows its keys at its foot.
- A long line of tool output ends with an ellipsis instead of being cut without a sign.
- The context screen leaves its bar empty and says window not known when the model's window is unknown.
- The queue dock counts hidden messages as above or below, and its focused hint keeps every key at narrow widths.
- The quit dialog puts each outcome under its choice on narrow screens, and the keys of the diff fit at 60 columns.
- A failed turn closes with a cross instead of a check mark, keeping its time and tokens.
- Long text on Home, in the model list, help, settings and transcript notices is clipped with an ellipsis or wrapped instead of cut mid-word.
- Find keeps its match count and escape hint beside a long query.
- Help says tab completes a command or a file name.

### Scripts and upkeep

- `-C` or `--cwd <PATH>` runs `ez` in another folder. `--prompt <TEXT>` gives the prompt as a value, `-p -` reads it from standard input, and `--headless` is another name for `--print`.
- `-c` or `--continue` goes on with the last session of the folder, and starts a new one when there is none.
- `--auto-approve`, or `--yolo`, allows trusted actions in a headless run, like `--yes`.
- `ez usage --json` prints the tokens used today and in the last seven days, by day and by model. `--days <N>` changes the number of days, which are counted in UTC. The counts come from `usage.jsonl` in `~/.local/share/ezcode`, to which every finished turn adds one line. The file stays on your computer.
- `--no-agents-md` leaves instruction files out of a run, and an instruction file that several links lead to is read once.
- A link to `ez` named `ezcode` runs the same program and shows that name in its help and version.
- `ez doctor` says what to do in a terminal that does not report 24-bit colour. (#266)
- `ez -p` prints one reply and exits. `ez --json` prints events, one JSON object per line. (#91)
- `ez -p` and `ez --json` take a quoted prompt, words on the command line, or standard input; `--` ends options for a prompt that starts with a hyphen, options can appear anywhere, and value options accept `--option=value`.
- `--no-session` runs `-p` or `--json` without saving a session log, and `-r` or `--resume` continues a saved session in either mode from its folder and history. A missing session, an invalid session id, or a folder that is gone exits 1 before the screen opens or the turn starts.
- Each subcommand has its own help such as `ez doctor --help`; `--help` and `--version` work anywhere, and `-p` and `--json` cannot be combined.
- In `-p` only the model's reply goes to standard output, with tool errors and refusals on standard error; `--json` writes only JSON lines to standard output. Headless refusals say that headless mode cannot ask and point to `--yes`, and no `needs_you` status is reported when no one is asked.
- Ctrl-C or SIGTERM stops a headless turn cleanly with exit code 130 or 143, emits `turn.stopped` in JSON mode, and a second signal exits at once. Closing the reader of standard output stops quietly with exit code 0.
- SIGTERM or SIGHUP while the screen is open restores the terminal and exits with 128 plus the signal number, and a panic restores the terminal too.
- Network and update errors include the underlying cause.
- Commands that do not need a project folder still work from a deleted current directory; commands that need it say `cannot read the current folder`.
- Configuration files can include a `$schema` string for editor checks; `ez` keeps it when saving, includes it in `ez schema` output, and rejects a non-string value.
- `ez doctor` lists providers alphabetically: those with an environment key, those in your config, the current one and answering local servers. A missing key is shown as `info`, not a warning. (#91)
- `ez doctor` exits 1 when any check fails, while warnings still exit 0; `ez server stop` says when the server is not running.
- Install `ez` with npm as `ezcode-cli`, or with an install script that checks the SHA-256 digest of the newest release and puts `ez` in `~/.local/bin`. (#219)
- On Windows, the release includes `ez-windows-x86_64.tar.gz` with `ez.exe` and `install.ps1`, and `ez update` replaces the running program after checking the digest with certutil. The next update removes the program it replaced, and `install.ps1` works while `ez` runs. (#326)
- `ez update` changes nothing when npm, Homebrew or the package manager of the system installed `ez`, and says what to use instead.
- On Linux the program is 11 MB for ARM and 14 MB for Intel and AMD. The memory it uses was measured on a Mac. (#268)
- `ez doctor` checks the setup, `ez update` installs the newest release, and `ez schema` prints a schema for the configuration file. (#128, #198)
- On a Linux without a keyring, `ez doctor` says so, and `ez` uses the key in the environment variable without asking the keyring again. (#264)
- `ez` sends no telemetry. The [privacy page](https://ezcodeoss.dev/docs/privacy) lists every address it contacts. (#236)
- Asking for the server's status before a window connects no longer ends the background server.
- A `--model` override on a resumed headless session is saved only after its provider and key are ready, so a failed override leaves the saved model unchanged.
- Provider request errors include the underlying cause, such as a refused connection, a certificate or a name that was not found, without printing a key or an address query.
