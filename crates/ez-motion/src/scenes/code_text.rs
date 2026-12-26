//! Lines of code to stream through a scene.

use std::sync::LazyLock;

const CODE: [&str; 12] = [
    "pub async fn build(&mut self, goal: &Goal) -> Result<Patch> {",
    "let plan = self.lead.plan(goal).await?; // think first",
    "for step in plan.steps() { crew.send(step.clone())?; }",
    "match event { Event::Edit(path) => apply(path)?, Event::Done => break, }",
    "let diff = repo.diff(\"main\")?; assert!(diff.is_clean());",
    "while let Some(line) = stream.next().await { screen.push(line?); }",
    "impl Tool for ReadFile { type Args = PathBuf; const NAME: &str = \"read\"; }",
    "cargo test --workspace && git commit -m \"fix: ship it\"",
    "if tests.failed() > 0 { return Err(Fix::Again(tests)); }",
    "let ez = Session::open(\".\").with_model(model).start().await?;",
    "const FRAME: Duration = Duration::from_millis(16); // never late",
    "self.queue.retain(|job| !job.is_done()); self.draw(frame)?;",
];
const KEYWORDS: [&str; 18] = [
    "pub", "async", "fn", "let", "for", "in", "match", "while", "if", "return", "impl", "type", "const", "await",
    "self", "mut", "break", "move",
];

/// A line as its characters, each with how strongly it is drawn.
pub(super) type Line = Vec<(char, usize)>;

/// The lines with their spaces and a gap at the end.
pub(super) static LINES: LazyLock<Vec<Line>> = LazyLock::new(|| CODE.into_iter().map(weigh).collect());
/// The lines without spaces, for scenes that need every cell filled.
pub(super) static TIGHT: LazyLock<Vec<Line>> = LazyLock::new(|| {
    let tight = |line: &Line| line.iter().copied().filter(|(ch, _)| *ch != ' ').collect();
    LINES.iter().map(tight).collect()
});

fn weigh(line: &str) -> Line {
    let padded = format!("{line}    ");
    let mut left = padded.as_str();
    let mut weighed = Line::new();
    while let Some(first) = left.chars().next() {
        let run = |same: fn(char) -> bool| left.find(|ch| !same(ch)).unwrap_or(left.len());
        let (len, weight) = if left.starts_with("//") {
            (left.len(), 2)
        } else if first == '"' {
            (left[1..].find('"').map_or(left.len(), |end| end + 2), 7)
        } else if first.is_ascii_digit() {
            (run(|ch| ch.is_ascii_digit()), 7)
        } else if first.is_ascii_alphabetic() || first == '_' {
            let len = run(|ch| ch.is_ascii_alphabetic() || ch == '_');
            let weight = match first {
                _ if KEYWORDS.contains(&&left[..len]) => 8,
                'A'..='Z' => 9,
                _ => 5,
            };
            (len, weight)
        } else {
            (first.len_utf8(), 4)
        };
        let (word, rest) = left.split_at(len);
        weighed.extend(word.chars().map(|ch| (ch, weight)));
        left = rest;
    }
    weighed
}

/// The character at a place on a line that repeats in both directions.
pub(super) fn at(line: &Line, place: f64) -> (char, usize) {
    line[place.rem_euclid(line.len() as f64) as usize]
}

#[cfg(test)]
mod tests {
    use super::{CODE, LINES, TIGHT, at};

    #[test]
    fn every_word_keeps_its_weight() {
        let shown = |line: usize| -> String {
            let weights = LINES[line].iter().map(|(_, weight)| weight.to_string());
            weights.collect()
        };
        assert_eq!(&shown(4)[..28], "8884555544455554555547777774");
        let comment = "// think first    ";
        assert!(shown(1).ends_with(&format!("4{}", "2".repeat(comment.len()))));
        for (line, code) in LINES.iter().zip(CODE) {
            let text: String = line.iter().map(|(ch, _)| *ch).collect();
            assert_eq!(text, format!("{code}    "));
        }
    }

    #[test]
    fn a_line_repeats_both_ways() {
        let line = &TIGHT[0];
        assert_eq!(at(line, -1.0), line[line.len() - 1]);
        assert_eq!(at(line, line.len() as f64), line[0]);
    }
}
