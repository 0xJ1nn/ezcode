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

Every package has a working port: `ez-protocol`, `ez-models`, `ez-tools`, `ez-core`, `ez-skills`, `ez-sandbox`, `ez-motion`, `ez-tui`, `ez-bench` and the `ezb` command. `blood check`, `blood test` (206 tests), `blood lint` and `blood build ez.main` pass. Print and JSON modes, the interactive TUI, setup, sessions, permissions, checkpoints and rewind, skills, the model picker, `doctor`, `schema`, `import` and `update` are wired. `ezb update` follows the `blood-v` prereleases and replaces the `ezb` program.

The port follows the Rust build as it stood when the port began, and the following are still missing or differ from the Rust build:

- **Background server.** `ez server status|stop|run` is not ported. The TUI runs its sessions in-process, so a turn stops when the window closes instead of continuing in a background process.
- **Newer Rust TUI flow.** The Rust build now opens a five-step setup (Look, Provider, Model, Permissions, Ready), groups the model picker by provider, and shows one of 51 Home scenes. The Blood TUI keeps the earlier six-step setup (Provider, Model, Look, Permissions, Motion, Ready), a flat model picker, and loader-style Home animation.
- **Newer Rust fixes.** The shared sandbox secret-pattern table (#277), catalog memory and key checks (#312) and bench memory measurement (#313) landed after the port started and are not all in Blood yet; the Blood sandbox keeps its own secret-pattern list.
- **Catalog refresh.** The TUI host reads and refreshes the models.dev catalog into `catalog-7.json`; headless runs and `doctor` read the cached copy without refreshing, and conditional requests (ETag) are not implemented.
- **Bench tasks.** `ez-bench tasks` fences runs with the macOS sandbox only; the peer-CLI race and task comparisons are ported but have not been run against every real tool.


## Releasing

Maintainers publish previews with the [`blood release`](../.github/workflows/release-blood.yml) workflow. See [`docs/releasing.md`](../docs/releasing.md#blood-previews).
