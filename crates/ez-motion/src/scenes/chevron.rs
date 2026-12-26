//! The prompt sign of the icon, with code running through it.

use std::f64::consts::TAU;

use super::shape::{Near, P3, Part, outline, slab};
use crate::loader::Frame;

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

pub(super) fn chevron(near: &mut Near, [x, y, z]: P3, a: f64) {
    const OUTLINE: [[f64; 2]; 6] = [
        [-0.78, 1.12],
        [-0.2, 1.12],
        [0.92, 0.0],
        [-0.2, -1.12],
        [-0.78, -1.12],
        [0.34, 0.0],
    ];
    let p = a / TAU * 3.0 % 1.0;
    let band = 1.25 - p * 1.7;
    let lit = (y.abs() - band).abs() < 0.13;
    let part = if lit { Part::Accent } else { Part::Ink };
    near.add(slab(outline(x + 0.1, y, &OUTLINE), z, 0.24) * 0.95, part);
}

/// Every character of an object becomes one of the code that runs through it.
pub(super) fn fill_with_code(frame: &mut Frame, phase: f64) {
    let lines = CODE.map(|line| -> Vec<char> { line.chars().filter(|ch| *ch != ' ').collect() });
    for (row, line) in frame.rows.iter_mut().zip(lines.iter().cycle()) {
        let long = line.len() as f64;
        let shift = (phase * long * 2.0).floor();
        for (i, cell) in row.iter_mut().enumerate().filter(|(_, cell)| cell.ch != ' ') {
            cell.ch = line[(i as f64 - shift).rem_euclid(long) as usize];
        }
    }
}
