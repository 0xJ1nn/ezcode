//! Live `ez-crew` persistence for crew members, roles, and schedules.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ez_crew::{
    Member, MemberPlace, MemberSchedule, Role, WorkPlace, load_crew, load_roles, parse_schedule, save_member,
};
use ez_protocol::{CrewAsk, CrewMemberDraft, CrewMemberRow, CrewNews, CrewPlace, CrewRoleRow, CrewScheduleRow};

use super::chats;

/// Executes a `CrewAsk` mutation (if any) and returns the refreshed `CrewNews::List`.
pub(super) fn handle_crew(user_dir: Option<&Path>, project_root: &Path, active_work: bool, ask: CrewAsk) -> CrewNews {
    let mut problems = Vec::new();
    let res = match ask {
        CrewAsk::List | CrewAsk::StartActionSession { .. } => Ok(()),
        CrewAsk::SaveMember(draft) => save_member_draft(user_dir, project_root, *draft),
        CrewAsk::CreateChat {
            title,
            purpose,
            members,
            tags,
        } => chats::create_chat(project_root, title, purpose, members, tags),
        CrewAsk::SendChat { chat_id, from, body } => chats::send_chat_message(project_root, &chat_id, &from, &body),
        CrewAsk::CreateMeeting {
            question,
            members,
            chair,
        } => chats::create_meeting(project_root, question, members, chair),
        CrewAsk::AdvanceMeeting {
            meeting_id,
            member,
            note,
            decision,
            action_items,
        } => chats::advance_meeting(project_root, &meeting_id, member, note, decision, action_items),
    };
    if let Err(err) = res {
        problems.push(err);
    }
    let mut news = load_crew_news(user_dir, project_root, active_work);
    if let CrewNews::List {
        problems: ref mut list, ..
    } = news
    {
        list.extend(problems);
    }
    news
}

/// Loads members, roles, chats, messages (with mention resolution), and meetings via `ez-crew`.
pub(super) fn load_crew_news(user_dir: Option<&Path>, project_root: &Path, active_work: bool) -> CrewNews {
    let project_crew = project_root.join(".ez").join("crew");
    let user_roles = user_dir.and_then(Path::parent).map(|dir| dir.join("roles"));
    let project_roles = project_root.join(".ez").join("roles");
    let mut problems = Vec::new();
    let mut roles: BTreeMap<String, Role> = BTreeMap::new();
    for dir in user_roles.iter().chain(std::iter::once(&project_roles)) {
        match load_roles(dir) {
            Ok(list) => list.into_iter().for_each(|role| {
                roles.insert(role.slug.clone(), role);
            }),
            Err(error) => problems.push(error.to_string()),
        }
    }
    let raw_members = match load_crew(user_dir, Some(&project_crew)) {
        Ok(list) => list,
        Err(error) => {
            problems.push(error.to_string());
            Vec::new()
        }
    };
    let members = raw_members
        .iter()
        .cloned()
        .map(|member| member_row(member, &roles, active_work))
        .collect();
    let role_rows = roles.values().map(role_row).collect();
    let chat_rows = chats::load_chats_with_messages(project_root, &raw_members, &mut problems);
    let meeting_rows = chats::load_meeting_rows(project_root, &mut problems);
    CrewNews::List {
        members,
        roles: role_rows,
        chats: chat_rows,
        meetings: meeting_rows,
        problems,
    }
}

/// Looks up one action item `(owner, task)` for `StartActionSession`.
pub(super) fn find_meeting_action(project_root: &Path, meeting_id: &str, index: usize) -> Option<(String, String)> {
    chats::find_meeting_action(project_root, meeting_id, index)
}

fn save_member_draft(user_dir: Option<&Path>, project_root: &Path, draft: CrewMemberDraft) -> Result<(), String> {
    let slug = sanitize_slug(if draft.slug.trim().is_empty() {
        &draft.name
    } else {
        &draft.slug
    });
    if slug.is_empty() {
        return Err("member slug cannot be empty".to_owned());
    }
    let (place, root) = match draft.place {
        CrewPlace::User => (
            MemberPlace::User,
            user_dir
                .map(Path::to_path_buf)
                .unwrap_or_else(|| project_root.join(".ez").join("crew")),
        ),
        CrewPlace::Project => (MemberPlace::Project, project_root.join(".ez").join("crew")),
    };
    let folder = root.join(&slug);
    let mut member = Member::new(&slug, draft.name.trim(), place, folder.clone());
    member.role = draft.role.filter(|s| !s.trim().is_empty());
    member.does = draft.does.trim().to_owned();
    member.tags = draft
        .tags
        .into_iter()
        .map(|t| t.trim().trim_start_matches('#').to_owned())
        .filter(|t| !t.is_empty())
        .collect();
    member.model = draft.model.filter(|s| !s.trim().is_empty());
    member.look = draft.look.filter(|s| !s.trim().is_empty());
    member.character = draft.character.trim().to_owned();
    member.schedules = draft
        .schedules
        .iter()
        .map(|s| MemberSchedule {
            when: s.when.clone(),
            task: s.task.clone(),
            enabled: s.enabled,
        })
        .collect();
    save_member(&member).map_err(|e| e.to_string())?;
    let sched_path = folder.join("schedules.json");
    if !member.schedules.is_empty() {
        let json = serde_json::to_string_pretty(&member.schedules).map_err(|e| e.to_string())?;
        fs::write(&sched_path, json).map_err(|e| e.to_string())?;
    } else if sched_path.is_file() {
        let _ = fs::remove_file(&sched_path);
    }
    Ok(())
}

fn member_row(mut member: Member, roles: &BTreeMap<String, Role>, active_work: bool) -> CrewMemberRow {
    let sched_path = member.folder.join("schedules.json");
    if member.schedules.is_empty()
        && let Ok(raw) = fs::read_to_string(&sched_path)
        && let Ok(saved) = serde_json::from_str::<Vec<MemberSchedule>>(&raw)
    {
        member.schedules = saved;
    }
    let role_title = member
        .role
        .as_deref()
        .and_then(|slug| roles.get(slug))
        .map(|role| role.name.clone());
    let schedules: Vec<CrewScheduleRow> = member
        .schedules
        .iter()
        .map(|sched| CrewScheduleRow {
            when: sched.when.clone(),
            task: sched.task.clone(),
            enabled: sched.enabled,
            valid: parse_schedule(&sched.when).is_some(),
        })
        .collect();
    let status = if active_work {
        "working"
    } else if schedules.iter().any(|sched| sched.enabled) {
        "scheduled"
    } else {
        "ready"
    };
    CrewMemberRow {
        slug: member.slug,
        name: member.name,
        role: member.role,
        role_title,
        does: member.does,
        tags: member.tags,
        model: member.model,
        look: member.look,
        place: match member.place {
            MemberPlace::User => CrewPlace::User,
            MemberPlace::Project => CrewPlace::Project,
        },
        status: status.to_owned(),
        schedules,
        character: member.character,
        notes: member.notes,
        allow: member.may.allow,
        deny: member.may.deny,
        skills: member.skills,
        tools: member.tools,
    }
}

fn role_row(role: &Role) -> CrewRoleRow {
    let place = match role.place {
        WorkPlace::None => "none",
        WorkPlace::Build => "build",
        WorkPlace::Test => "test",
        WorkPlace::Check => "check",
        WorkPlace::Docs => "docs",
        WorkPlace::Release => "release",
    };
    CrewRoleRow {
        slug: role.slug.clone(),
        name: role.name.clone(),
        place: place.to_owned(),
        instructions: role.instructions.clone(),
        allow: role.may.allow.clone(),
        deny: role.may.deny.clone(),
    }
}

pub(super) fn sanitize_slug(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in input.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_end_matches('-').to_owned()
}
