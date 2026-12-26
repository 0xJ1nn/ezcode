# ezCODE in Blood (experimental)

The experimental build of the ezCODE CLI, written in [Blood](https://github.com/anomalyco/blood). The Rust
workspace in `crates/` is the stable build; this workspace is the port that is brought to parity with it. The rules
in the root `AGENTS.md` apply here too, with Blood in place of Rust where they differ.

## Status

Blood is pre-alpha and changes without compatibility before 1.0. The workspace pins the compiler to one release
in `workspace.blood` (`toolchain`). Do not change the pin without running `blood check` and `blood test` after.
Operational style lints are allowed in `blood-lint.json`; warnings about unused code, swallowed failures and
blocking sleeps stay on.

## Build and test

Install Blood from `https://github.com/anomalyco/blood`, then put it on `PATH`:

```sh
export PATH="$HOME/.blood/bin:$PATH"
cd blood
blood check
blood test
blood lint
blood build ez.main -o ez-blood
```

`blood test` runs the tests that reach a changed file and its callers, so it is the inner loop. Run
`blood check`, `blood lint` and `blood build` before finishing. Read the Blood skill shipped with the compiler
(`~/.blood/toolchains/v<version>/share/skill/SKILL.md`) and `blood guide language`, `blood guide std` and
`blood guide effects` before writing code.

## Layout

One package per Rust crate, with the same names and layers:

| Package | Rust crate | Job |
|---|---|---|
| `ez-protocol` | `crates/ez-protocol` | Events, images and wire types. |
| `ez-models` | `crates/ez-models` | Providers, catalog, streaming decoders and the fake provider. |
| `ez-tools` | `crates/ez-tools` | read, edit, write, shell, search, web, git and todo tools. |
| `ez-core` | `crates/ez-core` | Sessions, turn loop, permissions, config, checkpoints, JSONL logs and secrets. |
| `ez-skills` | `crates/ez-skills` | `SKILL.md` discovery and loading. |
| `ez-sandbox` | `crates/ez-sandbox` | The macOS seatbelt fence and its places. |
| `ez-motion` | `crates/ez-motion` | Loaders and Home scenes as pure frame functions. |
| `ez-tui` | `crates/ez-tui` | The full-screen terminal UI on `pkg/tui` and `pkg/terminal`. |
| `ez-bench` | `crates/ez-bench` | Speed targets and comparisons. |
| `ez` | `crates/ez` | The `ez-blood` binary: arguments, TUI, print and JSON modes. |

Layers point down only: `ez-protocol` has no workspace dependencies; `ez-models`, `ez-tools` and `ez-sandbox`
depend on it; `ez-core` depends on those; `ez-skills`, `ez-motion` and `ez-bench` sit above; `ez-tui` and `ez`
are surfaces. A package uses another package only through its public items.

## Rules

- No test reaches the network or a real model. Use `std.json`, `std.sys.MemFs`, `http.Client.Stub` or the
  in-package fake provider.
- Keep files under 400 lines, one concept per file, named in snake_case. `scripts/check-repo.mjs` enforces the
  same public-text rules here as everywhere in the repository.
- Write public items with `pub` and document them with one-line `///` comments. No comments that say what the
  code does; names carry that.
- Match the Rust build's wire names, JSON shapes, config keys, CLI flags and exit codes exactly. When the Rust
  build and this port differ, the difference is a bug in one of them; say which and fix it.
- No `unwrap`/`expect`/panic in Blood either: return typed failures through `fails { .. }` and handle them.
- Report what was run and what was not; a passing compile is not a passing feature.
