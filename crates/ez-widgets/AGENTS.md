# ez-widgets

Layer 3 feature crate: reads widget manifests (`widget.json`), selects widgets for a session (pinned first, then rule-driven), and renders declarative form widgets into native picture primitives.

## Rules

- May use only `ez-protocol` and `ez-core` of ours.
- No browser, HTML, or JavaScript; widgets produce native picture primitives drawn by the window.
- Every widget path must stay confined inside its folder or project root.
