# ez-sandbox

Layer 2, the fence around a command: what it can write, what it can read and what it can reach. macOS uses Seatbelt through `sandbox-exec`. Linux uses `bwrap` and a seccomp filter, and `ez` starts itself as a part of it: `run_fence` in `linux.rs` says how.

## Belongs here

- `Fence`, which turns a command into the same command inside the sandbox.
- The profile and the arguments for each system.
- For Linux: `mounts.rs`, what a command sees of the disk; `closed.rs`, the walk that finds secret files; `stand_ins.rs`, empty folders where a missing one must not appear, for a command but not for a server, which would leave them there for hours; `filter.rs` and `kernel.rs`, the calls to the kernel that are refused; `bridge.rs`, the way to the proxy.
- `Proxy`, the only way from a fenced command to the network. It asks its caller about each site.
- The list of folders that hold keys, and of files other programs run later.

## Does not belong here

- Deciding whether a command runs in the sandbox or outside it: `ez-core`.
- Starting the command and reading its output: `ez-tools`.
- Answering about a site: `ez-core` asks the user or the model.

## Rules

- Closed by default. A new exception says in a comment what needs it.
- Every way out that was found has a test in `tests/`, run against the real system.
- When the sandbox cannot be used, `is_available` says so. Nothing runs half fenced.
