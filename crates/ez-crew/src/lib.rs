//! Crew members, roles, tags, cross-member messaging, group chats, meetings, peer review, and schedules.

#![forbid(unsafe_code)]

pub mod meetings;
pub mod member;
pub mod messages;
pub mod roles;
pub mod schedule;

pub use meetings::{
    GroupChat, Meeting, MeetingPhase, MeetingResult, ReviewFinding, ReviewRequest, ReviewVerdict, TurnPolicy,
};
pub use member::{CrewError, Member, MemberOverrides, MemberPlace, MemberSchedule, load_crew, save_member};
pub use messages::{CrewMessage, MessageKind, MessageStore};
pub use roles::{Role, WorkPlace, effective_rules, load_roles, resolve_mentions};
pub use schedule::{EventTrigger, ScheduleKind, matches_event, parse_schedule};
