# ez-looks

Layer 3 feature crate: loads theme and look packs (`pack.json`), resolves crew states with fallback chains, and creates user packs from dropped files.

## Rules

- May use only `ez-protocol` and `ez-core` of ours.
- A pack holds data only: no scripts, no network URLs, and every asset path must stay inside the pack folder.
- A missing state falls back to its parent prefix (`work/think` -> `work` -> `here`).
