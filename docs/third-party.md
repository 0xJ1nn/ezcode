# Third-party code

Code in this repository that was ported from another project, and the licence that covers it.

## pi

`crates/ez-models/src/openai_chat.rs`, `crates/ez-models/src/chat_decoder.rs`,
`crates/ez-models/src/chat_request.rs` and `crates/ez-models/src/chat_usage.rs` follow the Chat Completions handling in
[`packages/ai/src/api/openai-completions.ts`](https://github.com/earendil-works/pi/blob/14b2f72c509293ca8dc9f947a4a5a5ef7cfbfc7c/packages/ai/src/api/openai-completions.ts)
of [pi](https://github.com/earendil-works/pi), commit `14b2f72c509293ca8dc9f947a4a5a5ef7cfbfc7c`.

The phrases in `crates/ez-models/src/overflow.rs` follow
[`packages/ai/src/utils/overflow.ts`](https://github.com/earendil-works/pi/blob/e2e8a4fb23c73d2be490dc6b70d1fdf654e7cafd/packages/ai/src/utils/overflow.ts)
of the same project, commit `e2e8a4fb23c73d2be490dc6b70d1fdf654e7cafd`.

MIT License

Copyright (c) 2026 Earendil Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Codex CLI

`crates/ez-sandbox/src/base.sbpl` follows the base policy
[`codex-rs/sandboxing/src/seatbelt_base_policy.sbpl`](https://github.com/openai/codex/blob/df2b8094829c2417ceefeff4a79f193d9be1d5d0/codex-rs/sandboxing/src/seatbelt_base_policy.sbpl)
of [Codex CLI](https://github.com/openai/codex), commit `df2b8094829c2417ceefeff4a79f193d9be1d5d0`. It was changed: what
may be read, written and reached is decided in `macos.rs`.

Apache License, Version 2.0. Copyright 2025 OpenAI. The full text is at
<https://www.apache.org/licenses/LICENSE-2.0>.
