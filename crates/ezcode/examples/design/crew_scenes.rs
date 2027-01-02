//! Sample Crew, Chats, Extensions, Themes, and Needs You preview scenes for the desktop app.

use ez_protocol::{
    CrewChatMessageRow, CrewChatRow, CrewMeetingRow, CrewMemberRow, CrewPlace, CrewRoleRow, CrewScheduleRow,
    MeetingActionRow,
};
use ezcode::{ChatsSub, CrewPromptAsk, ExtSub, Section, Theme, Window};

struct SampleMember<'a> {
    slug: &'a str,
    name: &'a str,
    role: &'a str,
    does: &'a str,
    status: &'a str,
    doing: &'a str,
    tags: &'a [&'a str],
    when: &'a str,
}

fn member(s: SampleMember<'_>) -> CrewMemberRow {
    CrewMemberRow {
        slug: s.slug.to_owned(),
        name: s.name.to_owned(),
        role: Some(s.slug.to_owned()),
        role_title: Some(s.role.to_owned()),
        does: s.does.to_owned(),
        tags: s.tags.iter().map(|t| (*t).to_owned()).collect(),
        model: Some("GLM-5.4".to_owned()),
        look: Some(format!("jelly/{}", s.slug)),
        place: CrewPlace::Project,
        status: s.status.to_owned(),
        schedules: vec![CrewScheduleRow {
            when: s.when.to_owned(),
            task: s.doing.to_owned(),
            enabled: true,
            valid: true,
        }],
        character: s.does.to_owned(),
        notes: s.doing.to_owned(),
        allow: vec!["git tag".to_owned()],
        deny: vec!["cargo publish".to_owned()],
        skills: Vec::new(),
        tools: Vec::new(),
    }
}

fn seed(window: &mut Window) {
    let members = vec![
        member(SampleMember {
            slug: "iris",
            name: "Iris",
            role: "Release lead",
            does: "Gets versions out of the door",
            status: "needs_you",
            doing: "Wants to push the tag v1.8.2",
            tags: &["release"],
            when: "6 min",
        }),
        member(SampleMember {
            slug: "otto",
            name: "Otto",
            role: "Reviewer",
            does: "Reads every change before I do",
            status: "working",
            doing: "Checking \"Rewrite the install page\"",
            tags: &["quality"],
            when: "2 min",
        }),
        member(SampleMember {
            slug: "moss",
            name: "Moss",
            role: "Tester",
            does: "Runs the tests and says what broke",
            status: "working",
            doing: "Running the slow tests of atlas",
            tags: &["quality", "release"],
            when: "6 min",
        }),
        member(SampleMember {
            slug: "pim",
            name: "Pim",
            role: "Package keeper",
            does: "Looks after the packages",
            status: "ready",
            doing: "Updated 3 packages and opened a pull request",
            tags: &["upkeep"],
            when: "09:20",
        }),
        member(SampleMember {
            slug: "quill",
            name: "Quill",
            role: "Writer",
            does: "Keeps the documentation true",
            status: "ready",
            doing: "Fixed two dead links",
            tags: &["docs"],
            when: "Friday, 16:04",
        }),
    ];
    let roles = vec![
        CrewRoleRow {
            slug: "release-lead".to_owned(),
            name: "Release lead".to_owned(),
            place: "release".to_owned(),
            instructions: "Tags alone, asks before a push.".to_owned(),
            allow: vec!["git tag".to_owned()],
            deny: vec!["cargo publish".to_owned()],
        },
        CrewRoleRow {
            slug: "reviewer".to_owned(),
            name: "Reviewer".to_owned(),
            place: "check".to_owned(),
            instructions: "Reads every change, edits nothing.".to_owned(),
            allow: vec!["read".to_owned()],
            deny: vec!["edit".to_owned()],
        },
    ];
    let chats = vec![CrewChatRow {
        id: "release".to_owned(),
        title: "Release".to_owned(),
        purpose: "Get each version of atlas out without a surprise".to_owned(),
        members: vec![
            "iris".to_owned(),
            "otto".to_owned(),
            "moss".to_owned(),
            "quill".to_owned(),
        ],
        tags: vec!["release".to_owned(), "quality".to_owned()],
        messages: vec![
            CrewChatMessageRow {
                id: 1,
                from: "you".to_owned(),
                to: "release".to_owned(),
                body: "We want 1.8.2 out today. What is missing?".to_owned(),
                at: "14:01".to_owned(),
                mentions: Vec::new(),
                untrusted: false,
            },
            CrewChatMessageRow {
                id: 2,
                from: "iris".to_owned(),
                to: "release".to_owned(),
                body: "Two lines in the changelog and a green run. @moss, the run is yours.".to_owned(),
                at: "14:02".to_owned(),
                mentions: vec!["moss".to_owned()],
                untrusted: false,
            },
            CrewChatMessageRow {
                id: 3,
                from: "moss".to_owned(),
                to: "release".to_owned(),
                body: "Mine! 112 tests, two minutes.".to_owned(),
                at: "14:03".to_owned(),
                mentions: Vec::new(),
                untrusted: false,
            },
        ],
    }];
    let meetings = vec![CrewMeetingRow {
        id: "m-1".to_owned(),
        question: "Where do jobs live?".to_owned(),
        members: vec!["moss".to_owned(), "otto".to_owned(), "pim".to_owned()],
        chair: "otto".to_owned(),
        phase: "action_items".to_owned(),
        views: vec![
            ("moss".to_owned(), "Redis for fast test resets".to_owned()),
            (
                "otto".to_owned(),
                "Postgres in the same transaction as the order".to_owned(),
            ),
            (
                "pim".to_owned(),
                "Postgres so there is no second server to maintain".to_owned(),
            ),
        ],
        decision: Some("Jobs live in Postgres, saved in the same transaction as the order.".to_owned()),
        reasons: vec!["Order and job save atomically.".to_owned()],
        dissent: vec!["Moss initially preferred Redis for test speed.".to_owned()],
        action_items: vec![
            MeetingActionRow {
                owner: "pim".to_owned(),
                task: "Find a package for jobs in Postgres".to_owned(),
            },
            MeetingActionRow {
                owner: "moss".to_owned(),
                task: "Write test where the app stops halfway".to_owned(),
            },
        ],
        vault_markdown: "# Where do jobs live?\n\nJobs live in Postgres.".to_owned(),
    }];
    let asks = vec![CrewPromptAsk {
        member: "iris".to_owned(),
        from: "Iris, for 6 min".to_owned(),
        title: "Push the tag v1.8.2?".to_owned(),
        command: "git push origin v1.8.2".to_owned(),
        context: "in atlas".to_owned(),
        live_session: None,
    }];
    window.load_crew_sample(members, roles, chats, meetings, asks);
}

/// Crew overview scene in Silver theme.
pub fn crew(window: &mut Window) {
    window.style.theme = Theme::Silver;
    seed(window);
    window.section = Section::Crew;
}

/// Group chat room scene.
pub fn chats(window: &mut Window) {
    window.style.theme = Theme::Silver;
    seed(window);
    window.section = Section::Chats;
    window.set_chats_sub(ChatsSub::Room("release".to_owned()));
}

/// Full-page Extensions scene.
pub fn extensions(window: &mut Window) {
    window.style.theme = Theme::Silver;
    seed(window);
    window.section = Section::Extensions;
    window.set_ext_sub(ExtSub::Servers);
}

/// Full-page Themes scene.
pub fn themes(window: &mut Window) {
    window.style.theme = Theme::Silver;
    seed(window);
    window.section = Section::Extensions;
    window.set_ext_sub(ExtSub::Themes);
}

/// Unified Needs You scene.
pub fn needs(window: &mut Window) {
    window.style.theme = Theme::Silver;
    seed(window);
    window.section = Section::NeedsYou;
}
