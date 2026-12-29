//! Words: the blocks of an answer's Markdown, and the names of what can be chosen.

use std::path::Path;

use ez_client::reading::{self, MdBlock, parse};
use ez_protocol::{Effort, PermissionMode};

use crate::session::{Block, Point, Run};

/// The name of a mode, and what a session may do in it.
pub const fn mode(mode: PermissionMode) -> (&'static str, &'static str) {
    match mode {
        PermissionMode::Plan => ("Plan", "Reads and asks, changes nothing"),
        PermissionMode::Ask => ("Ask", "Asks before every change"),
        PermissionMode::Build => ("Build", "Changes this project freely"),
        PermissionMode::Auto => ("Auto", "Never asks; risky steps are checked"),
        PermissionMode::Bypass => ("Bypass", "No limits and no checks"),
    }
}

/// The name of an effort, and what it means.
pub const fn effort(level: Effort) -> (&'static str, &'static str) {
    match level {
        Effort::Off => ("Off", "Answers without thinking first"),
        Effort::Low => ("Low", "Thinks a little"),
        Effort::Medium => ("Medium", "The balance most work needs"),
        Effort::High => ("High", "More, for hard problems"),
        Effort::Xhigh => ("Xhigh", "Very hard"),
        Effort::Max => ("Max", "As hard as the model can"),
    }
}

/// A project by the name of its folder.
pub fn folder(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Reads an answer, finished or still arriving.
pub fn blocks(answer: &str) -> Vec<Block> {
    let mut all: Vec<Block> = Vec::new();
    for block in parse(answer) {
        match block {
            MdBlock::Heading(_, words) => all.push(Block::Heading(runs(&words))),
            MdBlock::Paragraph(lines) => all.push(Block::Text(runs(&lines.join("\n")))),
            MdBlock::Item { depth, marker, lines } => {
                let point = Point {
                    depth,
                    // The window draws its own dot.
                    marker: (marker != "\u{2022}").then_some(marker),
                    words: runs(&lines.join("\n")),
                };
                if let Some(Block::List(points)) = all.last_mut() {
                    points.push(point);
                } else {
                    all.push(Block::List(vec![point]));
                }
            }
            MdBlock::Quote(lines) => all.push(Block::Quote(runs(&lines.join("\n")))),
            MdBlock::Rule => all.push(Block::Rule),
            MdBlock::Table { head, rows } => {
                let cells = |row: Vec<String>| row.iter().map(|cell| runs(cell)).collect();
                all.push(Block::Table(std::iter::once(head).chain(rows).map(cells).collect()));
            }
            MdBlock::Code { title, lines } => {
                let lines = lines.join("\n");
                all.push(Block::Code { title, lines });
            }
        }
    }
    all
}

fn runs(words: &str) -> Vec<Run> {
    let look = |run: reading::Run| {
        if run.code {
            Run::Code(run.text)
        } else if run.address {
            Run::Plain(format!(" ({})", run.text))
        } else if run.strong {
            Run::Strong(run.text)
        } else {
            Run::Plain(run.text)
        }
    };
    reading::runs(words).into_iter().map(look).collect()
}

#[cfg(test)]
mod tests {
    use super::blocks;
    use crate::session::{Block, Run};

    #[test]
    fn an_answer_keeps_its_blocks() -> Result<(), String> {
        let read = blocks(
            "## Done\n\nAll **good**:\n\n- one `a.rs`\n- two\n\n```rust\nfn main() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n",
        );
        let [
            Block::Heading(_),
            Block::Text(text),
            Block::List(points),
            Block::Code { title, lines },
            Block::Table(rows),
        ] = read.as_slice()
        else {
            return Err(format!("{read:?}"));
        };
        assert_eq!(text[1], Run::Strong("good".to_owned()));
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].words[1], Run::Code("a.rs".to_owned()));
        assert!(points[0].marker.is_none());
        assert_eq!((title.as_str(), lines.as_str()), ("rust", "fn main() {}"));
        assert_eq!(rows.len(), 2);
        Ok(())
    }

    #[test]
    fn half_an_answer_is_drawn_too() {
        assert_eq!(blocks("Now **so").len(), 1);
        assert!(matches!(blocks("```\nlet a").as_slice(), [Block::Code { .. }]));
    }
}
