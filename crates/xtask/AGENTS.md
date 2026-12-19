# xtask

The repository's task runner. It has no product behaviour: `cargo xtask check` runs the gates a change must pass, and `cargo xtask setup` installs the tools they need.

## Belongs here

- One module per check, named after what it checks.
- The order of the gates, so CI and a contributor's machine run the same commands.

## Does not belong here

- Formatting, linting or tests of the product crates; each gate calls the tool that owns them.
- Anything a product crate would import. Nothing depends on `xtask`.

## Rules

- The standard library only.
- Print a gate's name before it runs, and stop at the first failure, so a log names the step that broke.
