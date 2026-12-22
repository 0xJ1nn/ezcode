//! The list of skills a model starts with: names and what they are for, nothing more.

use crate::find::Skill;

/// The most room the list takes, in characters: about 2,000 tokens.
const ROOM: usize = 8_000;
/// The least a description is cut to before skills are left out.
const SHORTEST: usize = 40;

/// The part of the system prompt about skills. Empty when there are none the model may open.
pub fn list_for_model(skills: &[Skill]) -> String {
    let skills: Vec<&Skill> = skills.iter().filter(|skill| !skill.user_only).collect();
    if skills.is_empty() {
        return String::new();
    }
    let names: usize = skills.iter().map(|skill| skill.name.chars().count() + 5).sum();
    let each = (ROOM.saturating_sub(names) / skills.len()).max(SHORTEST);
    let mut text = "## Skills\n\nEach is a set of instructions for one job. When the task fits a description, open it \
with the skill tool before you start, and follow it. Do not open one that does not fit.\n"
        .to_owned();
    let mut left = skills.len();
    for skill in &skills {
        let line = format!("\n- {}: {}", skill.name, cut(&skill.description, each));
        if text.chars().count() + line.chars().count() > ROOM + SHORTEST {
            text.push_str(&format!("\n- and {left} more, which the user can name"));
            break;
        }
        text.push_str(&line);
        left -= 1;
    }
    text
}

fn cut(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= most {
        return text;
    }
    let kept: String = text.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}
