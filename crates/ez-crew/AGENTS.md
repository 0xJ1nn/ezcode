# ez-crew

Layer 3 feature crate: crew members you make, their roles, tags, cross-member messages, group chats, meetings, peer review checks, and schedules.

## Rules

- May use only `ez-protocol` and `ez-core` of ours.
- ezCODE brings no default crew members; the crew list starts empty until the user creates or imports one.
- A role never widens what a member's own rules forbid.
- Every cross-member message is persisted before it counts as sent, names its sender, grants no permissions, and propagates untrusted taint.
