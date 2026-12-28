# ez-skills

Layer 3, skills: folders with a `SKILL.md` that teach a model one job, in the open [Agent Skills](https://agentskills.io/specification) format.

## Belongs here

- Finding skills in a project's folders and the user's, also those of other tools.
- Finding the user's commands: Markdown files in `.ez/commands` and beside the config.
- Reading the head of a `SKILL.md`.
- Fetching skills from a repository, and remembering where each came from.
- The list a model starts with, and the `skill` tool that opens one.

## Does not belong here

- Running what a skill says: the model does that with the tools it has, under the same rules and in the same sandbox.
- Writing or changing the text of skills: that will come with the inbox, where the user accepts each one.
- Anything a screen draws.

## Rules

- A skill gives itself no rights. `allowed-tools` and commands inside the text are read as text.
- Nothing from a repository runs while a skill is installed, and nothing is replaced before the user saw the difference.
- A broken skill is left out. It never keeps `ez` from starting.
- The list stays the same for a whole session, so the provider's cache keeps working.
