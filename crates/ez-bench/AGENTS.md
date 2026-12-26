# ez-bench

Layer 3, the benchmark harness measuring real startup time, frame render latency, memory footprint, and side-by-side comparisons against installed coding CLIs.

## Four commands

- `ez-bench [path to ez]` measures the start time and memory of `ez --version` and of the other tools.
- `ez-bench speed [path to ez]` opens `ez` in a pseudo-terminal with a home folder of its own, and compares four measurements with their targets in `speed.rs`: the first frame, the time from key to screen, CPU use while it waits, and memory with a long session open. It fails when `ez` misses a target. `cargo xtask check` runs it on a release build, since a debug build is much slower.
- `ez-bench race [path to ez] [results.json]` opens `ez`, opencode, omp, Claude Code, Codex CLI and pi in turn, 25 times each, and reports the median time from launch to a typed letter on the screen, the memory they use while they wait, and their size on disk. `race.rs` has the method, and `results/` the runs the website quotes. Run it on a release build, in the commit it was built from, with nothing else running.
- `ez-bench tasks` gives the tasks in `tasks/` to `ez`, Claude Code, Codex and opencode, and reports for each run whether it passed, its time, requests, tokens and cost. `ez-bench tasks --help` lists the options. It needs the sandbox of macOS.

In `speed` and `race`, memory is what the processes have for themselves, also when it is compressed or swapped out: the footprint on macOS, and `RssAnon`, `RssShmem` and `VmSwap` in `/proc/<pid>/status` on Linux. The pages of program files are left out, since how many of them are in memory depends on the page cache. `process.rs` measures it. `speed` reports the mean of 15 rounds, each with a new background server, since the memory of a server differs by about 2 MB from one start to the next.

What makes the tools comparable:

- A proxy on this computer (`proxy.rs`) stands between each tool and the provider. It sets the same model in every request, counts the tokens, and is the only part that has the API key.
- Each run has a folder of its own, with a fresh copy of the task and an empty home folder. Each tool has its default settings, apart from the model, the provider and the permission to act without asking.
- The tool cannot write outside that folder, read the home folder of the user, the tasks or other runs, or reach the network apart from the proxy. The tests are copied in when the tool has ended.

## A task

`tasks/<name>/` has the file names of a [Harbor](https://www.harborframework.com/docs/tasks) task:

- `instruction.md`: what the tool is asked. It says everything the tests check.
- `environment/`: the files the tool starts with.
- `solution/solve.sh`: solves the task.
- `tests/test.sh`: ends with exit code 0 when the task is solved. Unlike in Harbor, both scripts run in the work folder.

`ez-bench tasks --check` uses no model. It fails when the tests of a task pass before the solution, or fail after it.

## Belongs here

- Real measurements against compiled release binaries and installed comparison tools.
- Honest reporting: skipped tools are listed as not installed, never fabricated.

## Does not belong here

- Hard-coded or synthetic competitor numbers.
- Product runtime logic.
