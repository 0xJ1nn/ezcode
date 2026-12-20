# Security Policy

## Supported Versions

ezCODE is pre-1.0. Only the latest release receives security fixes.

| Version           | Supported |
| ----------------- | --------- |
| Latest release    | Yes       |
| Older releases    | No        |
| `main` (unreleased) | No      |

## Reporting a Vulnerability

Do not open a public issue for a security problem.

Report it through GitHub private vulnerability reporting:
Security tab of <https://github.com/0xJ1nn/ezcode> → "Report a vulnerability".

Include:

- The ezCODE version (`ez --version`) and operating system
- The model provider and tool or integration involved, if any
- Steps to reproduce, with the smallest input that triggers the issue
- The impact you observed or expect
- Any logs or transcripts, with secrets and API keys removed

## Response Targets

- Acknowledgement: within 7 days of the report.
- Status update, including an assessment and next steps: within 14 days.
- Fixes are released as soon as they are verified. Reporters are credited unless
  they ask not to be.

## Scope

ezCODE runs crew members with the permissions of the user who starts them. Actions the
user approves, and actions the user has explicitly allowed, are not
vulnerabilities.

In scope:

- ezCODE executing an action the user did not approve, including when the action
  was triggered by a model that was steered by prompt injection from repository
  content, files, or tool output.
- Sandbox, permission, or approval checks that can be bypassed.
- Credentials or secrets leaked by ezCODE to a model provider, a log, a
  transcript, or a third party.
- Remote code execution or privilege escalation in the CLI, desktop app, or
  server.

Out of scope:

- A model producing incorrect or harmful text that the user then chooses to act
  on without ezCODE running an action.
- Prompt injection that only changes the model's output and does not cause
  ezCODE to act without approval.
- Vulnerabilities in third-party model providers, MCP servers, or other
  dependencies. Report those upstream; tell us if ezCODE's use of them makes the
  issue worse.
