# ezCODE in Blood (experimental)

An experimental port of the `ez` CLI to [Blood](https://github.com/anomalyco/blood), beside the stable Rust build in `crates/`. The port follows the same layers and keeps the Rust build's wire formats, config keys, CLI flags and exit codes.

The port is in progress and is not yet at parity with the Rust build. It ships as prereleases only:

- tag `blood-v<version>-preview.<n>`, marked prerelease and never latest
- command `ezb`, so the stable `ez` stays untouched
- archives `ezb-macos-aarch64.tar.gz`, `ezb-macos-x86_64.tar.gz`, `ezb-linux-aarch64.tar.gz` and `ezb-linux-x86_64.tar.gz`

The stable Rust build stays the default until this port matches it.

## Build

Install Blood from `https://github.com/anomalyco/blood` (this workspace pins `0.0.23` in `workspace.blood`), then:

```sh
export PATH="$HOME/.blood/bin:$PATH"
cd blood
blood pkg fetch
blood check
blood test
blood lint
blood build ez.main -o ezb
./ezb --version
```

Read [`AGENTS.md`](AGENTS.md) for the package layout, the rules and the commands.

## Status

Every package has a working port: `ez-protocol`, `ez-models`, `ez-tools`, `ez-core`, `ez-skills`, `ez-sandbox`, `ez-motion`, `ez-tui`, `ez-bench` and the `ezb` command. `blood check`, `blood test` (205 tests), `blood lint`, `blood build ez.main` and `blood build ez.bench.main` pass on macOS. Print and JSON modes, the interactive TUI, synchronized terminal output, bracketed paste, the five-step setup (Look, Provider, Model, Permissions, Ready) with live key checks, the provider-grouped model picker sorted newest first, the prompt effort and provider dials, the four Home scenes and three loaders (including the perspective raised cube), sessions, permissions, checkpoints and rewind, skills, `doctor`, `schema`, `import`, `update`, and the detached Unix-socket background server (`ezb server`, `ezb server stop`, `ezb server run`) are wired. `ezb update` follows the `blood-v` prereleases and replaces the `ezb` program.

Remaining differences or limits:

- **macOS Unix socket path length.** If `XDG_STATE_HOME` produces a socket path of 100 bytes or longer, `ezb` falls back to in-process session hosting and `ezb server run` reports that the path is too long.
- **Unverified platforms.** Linux (Landlock sandbox and live `/proc/<pid>/status`), Windows, and live upstream `models.dev` ETag/`304` exchange have not been exercised end-to-end here.
- **Bench tasks.** `ez-bench tasks` fences runs with the macOS sandbox only; peer-CLI race and task comparisons are ported but have not been run against every real tool.


## Releasing

Maintainers publish previews with the [`blood release`](../.github/workflows/release-blood.yml) workflow. See [`docs/releasing.md`](../docs/releasing.md#blood-previews).
