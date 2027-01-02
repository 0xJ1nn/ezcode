//! Headless Rune UI tests verifying live `ez-crew`, `ez-looks`, and `ez-widgets` flows in `ezcode`.

use std::path::PathBuf;

use ez_protocol::{
    CrewAsk, CrewMemberRow, CrewNews, CrewPlace, CrewScheduleRow, LookEntryRow, LookPackPlace, LookPackRow, LooksAsk,
    LooksNews, UiAction, UiUpdate, WidgetCardRow, WidgetPart, WidgetScope, WidgetTone, WidgetsAsk, WidgetsNews,
};

use super::opened;

#[test]
fn crew_sheet_requests_live_crew_and_renders_member_cards() {
    let mut test = opened();
    test.asked();

    test.window.click("go-Crew");
    test.frames();
    assert!(
        test.asked()
            .iter()
            .any(|action| matches!(action, UiAction::Crew(_, CrewAsk::List)))
    );

    let member = CrewMemberRow {
        slug: "iris".to_owned(),
        name: "Iris".to_owned(),
        role: Some("release-lead".to_owned()),
        role_title: Some("Release Lead".to_owned()),
        does: "Ships clean releases".to_owned(),
        tags: vec!["release".to_owned()],
        model: Some("anthropic/claude-sonnet".to_owned()),
        look: Some("miso/miso".to_owned()),
        place: CrewPlace::Project,
        status: "scheduled".to_owned(),
        schedules: vec![CrewScheduleRow {
            when: "weekday 09:00".to_owned(),
            task: "Check release notes".to_owned(),
            enabled: true,
            valid: true,
        }],
        character: "Calm and exact.".to_owned(),
        notes: String::new(),
        allow: Vec::new(),
        deny: Vec::new(),
        skills: Vec::new(),
        tools: Vec::new(),
    };
    test.says([UiUpdate::Crew(
        PathBuf::from("/work"),
        CrewNews::List {
            members: vec![member],
            roles: Vec::new(),
            chats: Vec::new(),
            meetings: Vec::new(),
            problems: Vec::new(),
        },
    )]);

    let tree = test.window.accessibility_json().to_string();
    assert!(tree.contains("Iris"), "expected member name in Crew sheet: {tree}");
    assert!(tree.contains("Release Lead"), "expected role title in Crew sheet");
    assert!(tree.contains("scheduled"), "expected member status badge in Crew sheet");
    assert!(
        tree.contains("1/1 schedule(s)"),
        "expected schedule summary in Crew sheet"
    );
}

#[test]
fn appearance_sheet_lists_discovered_look_packs_and_selects_one() {
    let mut test = opened();
    test.asked();

    test.window.click("appearance");
    test.frames();
    assert!(
        test.asked()
            .iter()
            .any(|action| matches!(action, UiAction::Looks(_, LooksAsk::List)))
    );

    let pack = LookPackRow {
        name: "miso".to_owned(),
        title: "Miso Pack".to_owned(),
        about: Some("Cat crew looks".to_owned()),
        by: Some("ez".to_owned()),
        license: "MIT".to_owned(),
        place: LookPackPlace::Project,
        looks: vec![LookEntryRow {
            id: "miso".to_owned(),
            name: "Miso Cat".to_owned(),
            kind: "picture".to_owned(),
            resolved_state: "here".to_owned(),
        }],
        has_background: false,
    };
    test.says([UiUpdate::Looks(
        PathBuf::from("/work"),
        LooksNews::List {
            packs: vec![pack],
            problems: Vec::new(),
        },
    )]);

    let tree = test.window.accessibility_json().to_string();
    assert!(tree.contains("Look packs"), "expected Look packs heading");
    assert!(tree.contains("Miso Pack"), "expected discovered pack title");
    assert!(
        tree.contains("Miso Cat (picture: here)"),
        "expected resolved look entry"
    );

    test.window.click("look-pack-miso");
    test.frames();
    assert_eq!(test.window.state.views.looks.selected.as_deref(), Some("miso"));
}

#[test]
fn panel_and_widgets_sheet_render_custom_ez_widgets_and_dismiss_them() {
    let mut test = opened();
    test.window.click("session-a");
    test.frames();
    test.asked();

    test.window.click("add-widget");
    test.frames();
    assert!(
        test.asked()
            .iter()
            .any(|action| matches!(action, UiAction::Widgets(_, WidgetsAsk::Load { .. })))
    );

    let release_card = WidgetCardRow {
        slug: "release".to_owned(),
        name: "Release checklist".to_owned(),
        about: "Tracks steps in RELEASE.md".to_owned(),
        place: WidgetScope::Project,
        selected: true,
        parts: vec![
            WidgetPart::Bar {
                label: "Release checklist".to_owned(),
                done: "2".to_owned(),
                total: "3".to_owned(),
                percent: 67,
            },
            WidgetPart::Row {
                label: "Tag commit".to_owned(),
                value: "done".to_owned(),
                tone: WidgetTone::Good,
            },
        ],
    };
    test.says([UiUpdate::Widgets(
        PathBuf::from("/work"),
        WidgetsNews::Loaded {
            selected_builtins: vec!["changes".to_owned()],
            custom: vec![release_card],
            problems: Vec::new(),
        },
    )]);

    // Visible in the Custom section of the open Widgets modal sheet.
    let sheet_tree = test.window.accessibility_json().to_string();
    assert!(sheet_tree.contains("Custom"));
    assert!(sheet_tree.contains("Release checklist"));

    // Close the modal sheet and verify the custom widget card renders live parts in the side panel.
    test.window.click("close-sheet");
    test.frames();
    let panel_tree = test.window.accessibility_json().to_string();
    assert!(panel_tree.contains("Release checklist"));
    assert!(panel_tree.contains("2 / 3"));
    assert!(panel_tree.contains("Tag commit"));

    test.asked();
    test.window.click("dismiss-widget-release");
    test.frames();
    assert!(test.asked().iter().any(|action| matches!(
        action,
        UiAction::Widgets(_, WidgetsAsk::Load { dismissed, .. }) if dismissed.iter().any(|d| d == "release")
    )));
}

#[test]
fn rail_switches_between_crew_chats_extensions_and_needs() {
    let mut test = opened();
    test.asked();

    test.window.click("go-Crew");
    test.frames();
    assert_eq!(test.window.state.section, crate::crew_view::Section::Crew);

    test.window.click("rail-chats");
    test.frames();
    assert_eq!(test.window.state.section, crate::crew_view::Section::Chats);

    test.window.click("go-Extensions");
    test.frames();
    assert_eq!(test.window.state.section, crate::crew_view::Section::Extensions);

    test.window.click("rail-needs");
    test.frames();
    assert_eq!(test.window.state.section, crate::crew_view::Section::NeedsYou);

    test.window.click("rail-sessions");
    test.frames();
    assert_eq!(test.window.state.section, crate::crew_view::Section::Sessions);
}
