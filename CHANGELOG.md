# Changelog

User-facing changes in each ezCODE release, newest first. Each PR with a change
users will notice adds its line under Unreleased; at release the section gets the
version and date, and its text becomes the GitHub release notes.

## Unreleased

- The website has a new look, shows the terminal at work and has docs for the v0.1 build.
- The website scrolls smoothly on phones: recordings no longer stall the page, and the space scene does less work while you scroll.
- `ez --version` prints the version. Every other argument reports that the command line is not built yet.
- The terminal UI uses the brand look: ez dark, ez light, ez mono and 16-colour themes, framed session items, header chips, keycaps and coloured meters.
- Session tabs, the bottom bar, token lines, tool calls and thinking can each be drawn in several styles, chosen in Settings or the config's `styles` section.
- The prompt grows and scrolls with its text, folds long pastes into clickable tags, lists slash commands above it, and help covers commands and common shortcuts with at most three hint keys on screen.
- Stopping, a dropped connection, a malformed tool call or a resume no longer breaks a session: the next message always works. Dropped requests are sent again, `r` then Enter tries a failed turn again, and stopping works while a question is open. (#91)
- A provider `ez` does not know needs a `base_url`; its key is never sent to another provider's address. (#91)
- Questions are answered with a letter and Enter, or a click, so typing a reply never allows anything. A longer reply refuses the call and goes to the model. The question shows all of a command or edit. (#88)
- `always` allows exactly the command shown, until the turn it was said in ends. (#93, #100)
- A rule such as `npm *` no longer covers a second command joined to it, and a deny rule reaches every command and every spelling of a path. (#93)
- Changing a setting writes only that setting to your config file and keeps your comments. (#85)
- A project's own config can choose a look or a model and ask for more care. It can no longer set `base_url`, allow commands or loosen the permission mode; `ez` says when it left something out. (#85)
- Rewind takes back files and conversation together, shows what each turn would undo, works after a restart, and never overwrites a file changed outside `ez`. (#92)
- Compacting asks the model for a full summary and is still there on resume. (#92)
- Several sessions work at once, one per tab. A tab shows whether its session is working, needs you or is done, and keeps its own queue and draft. (#94)
- A saved session opens in the project it was made in, with its own model. (#94)
- Messages carry the real time of day, lists show how long ago a session was used, and toasts go away. (#94)
- Quitting ends the commands that are still running. (#94)
- Auto mode never asks: pick it in the bar's new mode menu, with shift+tab, `/auto`, Settings or `--mode auto`. Deny rules still refuse, new sessions start in your default mode, and a project cannot turn it on. (#100)
- A message written while a turn runs can be queued, steered (read before the next step) or steered now (stops the step first), from the prompt or from the queue, where it can also be edited or removed. `while_working` in the config, or Settings, picks what Enter does. (#103)
- Context, tokens, cache and cost sit in the bar under the prompt and are real: they come from the provider's own counts and the model's window. A number that is not known is left out. `context_window` in the config sets the window of a model the catalog does not know. (#106)
- The header shows the real git branch. Buttons at its two ends, or alt+b and alt+s, turn the side panels on and off at any width, and the choice is kept. (#106)
- The Context screen shows what fills the context, and the recap after quitting says how to resume. (#106)
- Replies keep their line breaks and show headings, numbered and nested lists, task lists, quotes, links and tables properly. Long words and addresses wrap instead of being cut. `copy` on a block of code copies it. (#104)
- A long session draws as fast as a short one, and a waiting session uses next to no CPU. (#104)
- The model keeps a to-do list for longer work, shown on the right with the files the session changed. `/diff`, or a click on a file, opens a viewer with one or two columns, marks for files you are happy with, and a way to send one back. `/commit` has the changes committed. (#95)
- A long output opens with a click, a failed edit looks like one, reading further up is no longer disturbed by new lines, and copy, retry and fork under a turn work. (#95)
- `^c` clears the prompt, then stops the turn, then quits when pressed again. Escape twice opens rewind. `@` finds a file of the project by a few letters. `!` runs a command of your own, which the model then sees. (#89)
- `^f` finds text in the session, folded outputs included, lights every match and steps through them. (#109)
- When a provider refuses a request, its own reason is shown, never with your key in it. An empty account is no longer retried as if the provider were busy. (#113)
- `ez` opens without waiting for saved sessions or the health check to be read. (#113)
- A fresh start picks no model for you: the first message opens the picker and waits. The picker searches every model as you type and works by click. A message that could not be sent comes back to the prompt, long errors are shown to the end, and `/setup` goes through setup again. (#114)
- A command can no longer hide from an allow rule behind a comment, `$'…'`, a here-document or an open quote: such a line asks. A deny rule finds a command behind a path, quotes, spaces, `sudo`, `env`, `xargs`, `bash -c` and other wrappers, in every mode. (#120)
- A rule for a path also holds for the file behind a link, and a question names both. Search passes over files a deny rule covers. Build mode asks before it changes files that run or steer other programs later, such as `.git`, `.vscode`, `.envrc` or a shell's startup file. (#121)
- `AGENTS.md` is read from the project, its repository and the folders up to your home. A link to a file outside the project is followed only when that file is Markdown. (#121)
- Your key stays with the provider: a redirect to another address is never followed, and saving a key no longer shows it in the list of running programs. Saved sessions are closed to other users of the computer. (#123)
- Opening a page follows a redirect only inside the same site; another site is asked for by itself. A rule for a site such as `https://docs.rs/*` covers that site only. (#123)
- Once a turn has read a web page, allow rules stop covering commands and pages until your next message, because a page can try to steer the model. With `--yes`, such a call is refused. Auto is unchanged. (#123)
- Looking at a repository (status, diff, log, show, branch) never starts a program its config or hooks name. (#124)
- A question writes out characters that hide or reorder text, and `ez -p` in a terminal writes out control codes instead of sending them. A pipe or file still gets exactly what the model wrote. (#124)
- A reply from Bedrock or Gemini that is cut off is tried again instead of counted as finished, and the reason a prompt was blocked or failed is shown. Calls made together over the Responses API run in the order they were made. Stopping a turn closes its connection at once. (#131)
- The model's reasoning goes back to it with every tool result: DeepSeek's `reasoning_content`, Gemini's and Claude's signatures, OpenAI's encrypted reasoning. DeepSeek's and Gemini's own services refuse a conversation without it. OpenAI is told to store nothing. (#129)
- Models think at medium effort unless you change it, with `/effort` or alt+t, in Settings, with `--effort` or with `effort` in the config. A model that lacks the level gets the next one up, and `/effort` says so. Claude's and Gemini's thinking is shown. (#132)
- OpenAI models are called through the Responses API, the only one that lets its newer models use tools while they think. A server set with `base_url` is still called the old way. (#132)
- A reply can be as long as the model allows instead of 8,192 tokens on Claude. (#130)
- Long sessions on Claude, direct or on Bedrock, no longer pay full price for the conversation at every step. Tokens written to the cache are counted and priced, and so are the ones Gemini thinks with. (#130)
- `ez doctor`, `--version` and `--help` work with a mistake in the config file, and doctor shows the mistake. `ez update` says that nothing is released yet. (#128)
- `ez` stays as fast with thousands of saved sessions as with a few, and says so when a session can no longer be saved. (#137)
- The model can read the part of a long output it was not shown. `--look mono` works. (#140)
- Claude on Bedrock and Mistral's models get their reasoning back as well. (#144)
- `CLAUDE.md` is read where a folder has no `AGENTS.md`, and so are your own instructions, from `~/.config/ezcode/AGENTS.md` or `~/.claude/CLAUDE.md`. (#146)
- Ask and Build ask before the model reads a file with secrets, such as `.env` or a private key, and search passes over it. (#146)
- A project's config is `.ez/config.jsonc`. (#146)
- Four modes. Build now runs commands in a sandbox without asking, and asks only when one has to leave it. Auto never asks either: it works in the sandbox and has the model check risky steps. Bypass is what Auto was: no questions, no sandbox, no checks. `/bypass`, `--mode bypass`. (#150)
- A command in the sandbox can change only the project and temporary folders, and cannot read your keys. Settings turns it off. macOS only for now. (#150)
- A command in the sandbox can reach the network over HTTP and HTTPS: Build asks once for each site, Auto has the model check it, and your rules for web addresses answer for you. (#152)
- Rewind, the files panel and the diff viewer cover what commands do to your files, not only edits: deleted, changed and new files come back or go away. Files git ignores are left out. (#154, #160)
- Skills in the open Agent Skills format work, also those written for other tools: from the project and from your home folder. The model opens one when it fits the task, or you do with `/name`. (#156)
- In the sandbox, curl and Python accept every site they accept outside it. (#158)
- The mode and the model sit in the prompt's bottom edge, on Home too, and the mode menu opens just above them. The other bar styles are still in Settings. (#164)
- `ez` takes less room: about a quarter less memory in use, less than half right after the daily model list is read, and a program file a third smaller. (#166)
- A waiting `ez` uses no CPU, new text shows up twice as often, fast scrolling no longer piles up, and a frame is never shown half drawn. (#168)
- The screen has light and colour: panes with an edge and a name in their own hue on a plain background, a light running around the conversation while `ez` works, lit tabs, rows, keys and gauges. `ez mono` and 16 colours stay plain. (#170)
- Steps, changes, code, questions and errors in a session have their own colours: named steps, code colours in changed lines, squares for what was added and removed, and a light on what is running. (#172)
- The right panel shows how fast the model writes, as a number and a graph, a gauge for the to-do list, and what was added and removed in each file. (#173)
- Usage, Context, Doctor, Sessions, Providers, Settings and the model list are full pages: tokens, cache, time and cost turn by turn, what fills the context and which files, checks by group, where a session stands, and prices as gauges. (#176)
- On the Sessions screen alt+f forks and alt+x deletes, after asking once more, and every button there works with a click. A very small window no longer ends `ez`. (#176)
- Frames are sent with fewer bytes, which helps over a slow connection. (#178)
- Times from a minute up read in minutes, such as `5m 4s`. (#180)
- Pages and panels stand on a plain background, as Home does; only their elements have colour. (#182)
- `ez` is tested on Linux. Where there is no keyring, it says what to install or which variable to set. Notices and problems in Doctor show their whole text. (#184)
- Setup asks only what it can change, shows all four modes, starts from your present choices and goes back a step with escape. The command list has groups and scrolls, so every command can be seen and clicked. (#185)

Nothing released yet. ezCODE is in development; see [the roadmap](docs/roadmap.md).
