//! The icons of the design: a 24-point grid, a 1.6-point line and round ends.

use rune::Icon;

/// Add something.
pub static PLUS: Icon = Icon::svg(
    "plus",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14M5 12h14"/></svg>"#,
);

/// Search, and what the scout does.
pub static FIND: Icon = Icon::svg(
    "find",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.3-4.3"/></svg>"#,
);

/// The crew.
pub static CREW: Icon = Icon::svg(
    "crew",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="8.5" r="3.2"/><path d="M3.5 19c.4-3.4 2.6-5 5.5-5s5.100 1.600 5.500 5M15.500 5.700a3.200 3.200 0 010 5.600M17.500 14.300c1.800.7 2.800 2.300 3 4.700"/></svg>"#,
);

/// Skills.
pub static BOLT: Icon = Icon::svg(
    "bolt",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M13 3.500L5.500 13.500h5.700L10.500 20.500 18.500 10.300h-6z"/></svg>"#,
);

/// Schedules.
pub static CLOCK: Icon = Icon::svg(
    "clock",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.200"/><path d="M12 7.500V12l3 2"/></svg>"#,
);

/// The vault.
pub static BOOK: Icon = Icon::svg(
    "book",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M12 6.500C10 5 7.300 4.700 4 5v13c3.300-.3 6 0 8 1.500 2-1.500 4.700-1.800 8-1.500V5c-3.300-.3-6 0-8 1.500zM12 6.500v13"/></svg>"#,
);

/// The left side of the window.
pub static SIDE_LEFT: Icon = Icon::svg(
    "side-left",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="4.5" width="17" height="15" rx="3"/><path d="M9.5 4.5v15"/></svg>"#,
);

/// The right side of the window.
pub static SIDE_RIGHT: Icon = Icon::svg(
    "side-right",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="4.5" width="17" height="15" rx="3"/><path d="M14.5 4.5v15"/></svg>"#,
);

/// Settings.
pub static GEAR: Icon = Icon::svg(
    "gear",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="2.800"/><path d="M12 3.500v2.700M12 17.800v2.700M3.500 12h2.700M17.800 12h2.700M6 6l1.900 1.900M16.100 16.100L18 18M18 6l-1.900 1.900M7.900 16.100L6 18"/></svg>"#,
);

/// Something opens below.
pub static DOWN: Icon = Icon::svg(
    "down",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"/></svg>"#,
);

/// Send.
pub static UP: Icon = Icon::svg(
    "up",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19V5M6 11l6-6 6 6"/></svg>"#,
);

/// Speak.
pub static MIC: Icon = Icon::svg(
    "mic",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="3.500" width="6" height="10.500" rx="3"/><path d="M5.500 11.500a6.500 6.500 0 0013 0M12 18v2.500"/></svg>"#,
);

/// What a session may do.
pub static SHIELD: Icon = Icon::svg(
    "shield",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3.500l7 2.500v5.500c0 4.300-2.800 7.300-7 9-4.200-1.700-7-4.700-7-9V6z"/></svg>"#,
);

/// What the builder does.
pub static EDIT: Icon = Icon::svg(
    "edit",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M4.500 19.500l1-4L16 5a2.100 2.100 0 013 3L8.500 18.500z"/><path d="M14 7l3 3"/></svg>"#,
);

/// What the tester does.
pub static FLASK: Icon = Icon::svg(
    "flask",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M9.500 4h5M10.500 4v5.500L5.500 18a1.700 1.700 0 001.500 2.500h10a1.700 1.700 0 001.500-2.500l-5-8.500V4M8 14.500h8"/></svg>"#,
);

/// What the reviewer does.
pub static EYE: Icon = Icon::svg(
    "eye",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12c2.200-4.200 5.200-6.300 9-6.300s6.800 2.100 9 6.300c-2.200 4.200-5.200 6.300-9 6.300S5.200 16.200 3 12z"/><circle cx="12" cy="12" r="2.600"/></svg>"#,
);

/// A file.
pub static FILE: Icon = Icon::svg(
    "file",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 5.500a2 2 0 012-2h6l4.500 4.500v10.500a2 2 0 01-2 2H8a2 2 0 01-2-2z"/><path d="M13.500 3.800V8.500h4.700"/></svg>"#,
);

/// A command.
pub static TERM: Icon = Icon::svg(
    "term",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="3.500" y="4.500" width="17" height="15" rx="3"/><path d="M7.500 9.500l2.700 2.500-2.700 2.500M12.500 15h4"/></svg>"#,
);

/// The one that is chosen.
pub static CHECK: Icon = Icon::svg(
    "check",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7"/></svg>"#,
);

/// A project.
pub static FOLDER: Icon = Icon::svg(
    "folder",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3.500 7.500a2 2 0 012-2h3.700l2.300 2.500h7a2 2 0 012 2v7.500a2 2 0 01-2 2h-13a2 2 0 01-2-2z"/></svg>"#,
);

/// The web.
pub static GLOBE: Icon = Icon::svg(
    "globe",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.200"/><path d="M3.800 12h16.400M12 3.800c4.800 5 4.800 11.400 0 16.400M12 3.800c-4.800 5-4.800 11.400 0 16.400"/></svg>"#,
);

/// The to-do list.
pub static LIST: Icon = Icon::svg(
    "todo",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7l1.600 1.600L8.500 5.500M4 16l1.600 1.600 2.900-3.100M12 7h8M12 16.500h8"/></svg>"#,
);

/// A tool from elsewhere.
pub static PLUG: Icon = Icon::svg(
    "plug",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M9 3.500V8M15 3.500V8M6.500 8h11v3.500a5.500 5.500 0 01-11 0zM12 17v3.500"/></svg>"#,
);

/// Close what is open.
pub static CLOSE: Icon = Icon::svg(
    "close",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 6l12 12M18 6L6 18"/></svg>"#,
);

/// How things look.
pub static LOOK: Icon = Icon::svg(
    "look",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.200"/><path d="M12 3.800v16.400" /><path d="M12 6.500l5.500 3M12 10l7.800 1.700M12 14h7.500M12 17.500h4.700"/></svg>"#,
);

/// What changed.
pub static DIFF: Icon = Icon::svg(
    "diff",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 3.500h8l4 4v13H6z"/><path d="M12 8.500v5M9.500 11h5M9.500 17h5"/></svg>"#,
);

/// The board of cards.
pub static GRID: Icon = Icon::svg(
    "grid",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="6.800" height="6.800" rx="1.800"/><rect x="13.200" y="4" width="6.800" height="6.800" rx="1.800"/><rect x="4" y="13.200" width="6.800" height="6.800" rx="1.800"/><rect x="13.200" y="13.200" width="6.800" height="6.800" rx="1.800"/></svg>"#,
);

/// How much the model holds.
pub static QUEUE: Icon = Icon::svg(
    "queue",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6.500h16M4 12h11M4 17.500h6"/></svg>"#,
);

/// More about something.
pub static DOTS: Icon = Icon::svg(
    "dots",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h.01M12 12h.01M19 12h.01" stroke-width="2.6"/></svg>"#,
);

/// ez itself.
pub static WAND: Icon = Icon::svg(
    "wand",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M5 19L15.500 8.500M14 4.500v3M12.500 6h3M19 10v3M17.500 11.500h3M8.500 5v2M7.500 6h2"/></svg>"#,
);

/// Further down.
pub static DOWN_ARROW: Icon = Icon::svg(
    "down-arrow",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14M6 13l6 6 6-6"/></svg>"#,
);

/// A commit.
pub static COMMIT: Icon = Icon::svg(
    "commit",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3.400"/><path d="M3.500 12h5M15.500 12h5"/></svg>"#,
);

/// A pull request.
pub static PULL_REQUEST: Icon = Icon::svg(
    "pr",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="6.500" cy="6" r="2.200"/><circle cx="6.500" cy="18" r="2.200"/><circle cx="17.500" cy="18" r="2.200"/><path d="M6.500 8.200v7.600M17.500 15.800V9.500a3 3 0 00-3-3h-2.500M14 4l-2.500 2.500L14 9"/></svg>"#,
);

/// Copy something.
pub static COPY: Icon = Icon::svg(
    "copy",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="8.500" y="8.500" width="11.500" height="11.500" rx="2.500"/><path d="M15.500 5.500a2 2 0 00-2-2H6a2 2 0 00-2 2v7.500a2 2 0 002 2"/></svg>"#,
);

/// Going back.
pub static BACK: Icon = Icon::svg(
    "back",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M8 6L3.500 10.500 8 15M4 10.500h10a6 6 0 010 12h-1" transform="translate(0 -2)"/></svg>"#,
);

/// Something written down.
pub static NOTE: Icon = Icon::svg(
    "note",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M5 5.500a1.500 1.500 0 011.500-1.500h11A1.500 1.500 0 0119 5.500V14l-5 5.500H6.500A1.500 1.500 0 015 18zM19 14h-3.500a1.500 1.500 0 00-1.500 1.500v4M8.500 8.500h7M8.500 12h4"/></svg>"#,
);

/// Go back one page.
pub static LEFT: Icon = Icon::svg(
    "left",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M15 6l-6 6 6 6"/></svg>"#,
);

/// There is more behind it.
pub static RIGHT: Icon = Icon::svg(
    "right",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M9 6l6 6-6 6"/></svg>"#,
);

/// Opens outside the window.
pub static OUT: Icon = Icon::svg(
    "out",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M8 16L17 7M9 7h8v8"/></svg>"#,
);

/// Something is not certain.
pub static WARN: Icon = Icon::svg(
    "warn",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4.500l8.500 14.500h-17z"/><path d="M12 10v4M12 16.500h.01"/></svg>"#,
);

/// Do it once more.
pub static RELOAD: Icon = Icon::svg(
    "reload",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M19.500 12a7.500 7.500 0 11-2.300-5.400M19.500 4v4.500H15"/></svg>"#,
);

/// What something costs.
pub static COIN: Icon = Icon::svg(
    "coin",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.200"/><path d="M14.700 9.300c-.5-1-1.500-1.500-2.700-1.500-1.600 0-2.700.8-2.700 2 0 3 5.600 1.300 5.600 4.400 0 1.300-1.200 2.100-2.900 2.100-1.400 0-2.500-.6-3-1.700M12 6v12"/></svg>"#,
);

/// Sessions on the rail.
pub static STACK: Icon = Icon::svg(
    "stack",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4l8.500 4.300L12 12.600 3.500 8.300z"/><path d="M4 12.200l8 4 8-4M4 16l8 4 8-4"/></svg>"#,
);

/// Group chats on the rail.
pub static TALK: Icon = Icon::svg(
    "talk",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M14.500 11.500a5.500 5 0 01-8 4.400L3.500 17l.9-2.700a5.500 5 0 1110.100-2.800z"/><path d="M16.900 9.300a5.200 4.800 0 013 7.700l.8 2.500-2.700-1a5.500 5 0 01-6.200-.7"/></svg>"#,
);

/// A structured meeting.
pub static MEET: Icon = Icon::svg(
    "meet",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="13" rx="5" ry="3.200"/><circle cx="12" cy="5.500" r="1.800"/><circle cx="4.500" cy="13" r="1.800"/><circle cx="19.500" cy="13" r="1.800"/><circle cx="12" cy="20" r="1.500"/></svg>"#,
);

/// Roles and tags.
pub static TAG: Icon = Icon::svg(
    "tag",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M4 5.500A1.500 1.500 0 015.500 4h6.200l8 8a1.800 1.800 0 010 2.500l-5.200 5.200a1.800 1.800 0 01-2.500 0l-8-8z"/><path d="M8.300 8.300h.01" stroke-width="2.400"/></svg>"#,
);

/// Needs you notifications bell.
pub static BELL: Icon = Icon::svg(
    "bell",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 10a6 6 0 0112 0c0 5 2 6.500 2 6.500H4S6 15 6 10zM10 19.500a2.200 2.200 0 004 0"/></svg>"#,
);

/// One chat bubble.
pub static CHAT: Icon = Icon::svg(
    "chat",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M20 12a7.5 7.5 0 01-11 6.6L4 20l1.4-4.6A7.5 7.5 0 1120 12z"/></svg>"#,
);
