# Contributing to ezCODE

Thank you for helping. ezCODE is built by people and by coding agents working from the same rules, and the rules are short: [`AGENTS.md`](AGENTS.md). Read it before your first change.

## Before you start

- **Bugs:** open an issue with the bug template. Include `ez --version`, your OS and the smallest steps that reproduce it.
- **Features:** open an issue with the feature template first. A PR for a feature nobody agreed on may be closed, however good it is.
- **Work to pick up:** task cards in [`docs/tasks/`](docs/tasks/) with `status: ready`. Comment on the card's issue to claim it (none are `ready` at the moment).
- **Security problems:** never in a public issue. See [`SECURITY.md`](SECURITY.md).

## Setup

You need git and [rustup](https://rustup.rs). The repo pins its Rust version in `rust-toolchain.toml`, so rustup fetches the right one on first build.

```sh
git clone https://github.com/0xJ1nn/ezcode.git
cd ezcode
cargo xtask setup
cargo xtask check
```

`cargo xtask check` runs every gate CI runs. `lefthook` runs the fast checks before each commit.

### Working on the Blood build

The experimental port in [`blood/`](blood/README.md) runs on [Blood](https://github.com/anomalyco/blood), not Rust. Read [`blood/AGENTS.md`](blood/AGENTS.md) for its pinned compiler, build and test commands; the `check-blood` workflow runs its checks.

## Making a change

1. Branch from `main`, named `type/issue-slug`: `fix/252-dialog-border`. Without write access, fork the repository and branch there.
2. Change only the files the card lists, and write tests with the code.
3. Run `cargo xtask check` until it is clean.
4. Commit with a conventional message and one scope: `feat(tools): add search tool`.
5. Add a line to `CHANGELOG.md` under "Unreleased" if users will notice the change.
6. Open a PR and fill in every heading of the template.

## Pull requests

- One card or issue per PR, one logical change.
- PRs are squash-merged into `main`, and the branch is deleted afterwards.
- CI must be green. A red check is fixed in the code, never by weakening the check.
- Any visible change includes a capture: terminal output as text, UI as a screenshot or GIF. A screen change shows the design and the build side by side.
- Maintainers review intent and design; the gates cover style. Expect one round of notes at most for a well-scoped card.

## Using coding agents

You are welcome to use any coding agent or model. You are responsible for every line you submit: read it, run it, and be ready to explain it. Point your agent at `AGENTS.md`; most agents read it automatically, and `CLAUDE.md` points there too.

## Code of conduct

Everyone in this project follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
