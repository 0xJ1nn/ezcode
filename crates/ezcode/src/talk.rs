//! The parts of a conversation. Each has a name of its own that it keeps for as long as it is there.

use std::ops::{Deref, DerefMut};

use crate::session::Part;

/// The parts in their order, read as a slice.
#[derive(Debug, Clone, Default)]
pub struct Talk {
    parts: Vec<Part>,
    names: Vec<u64>,
    next: u64,
}

impl Talk {
    /// The name of the part at this place.
    pub(crate) fn name(&self, at: usize) -> Option<u64> {
        self.names.get(at).copied()
    }

    /// Adds a part at the end.
    pub(crate) fn push(&mut self, part: Part) {
        self.insert(self.parts.len(), part);
    }

    /// Adds a part before the one at `at`.
    pub(crate) fn insert(&mut self, at: usize, part: Part) {
        self.parts.insert(at, part);
        self.names.insert(at, self.next);
        self.next += 1;
    }

    /// Takes a part out.
    pub(crate) fn remove(&mut self, at: usize) {
        self.parts.remove(at);
        self.names.remove(at);
    }

    /// Moves a part before the one at `to`, and says where it is then.
    pub(crate) fn carry(&mut self, from: usize, to: usize) -> usize {
        let to = if from < to { to - 1 } else { to };
        let (part, name) = (self.parts.remove(from), self.names.remove(from));
        self.parts.insert(to, part);
        self.names.insert(to, name);
        to
    }

    /// Drops everything from `at` on.
    pub(crate) fn truncate(&mut self, at: usize) {
        self.parts.truncate(at);
        self.names.truncate(at);
    }

    /// Keeps the parts for which `stays` says so.
    pub(crate) fn retain(&mut self, mut stays: impl FnMut(&mut Part) -> bool) {
        let mut names = std::mem::take(&mut self.names).into_iter();
        self.parts.retain_mut(|part| {
            let name = names.next();
            let stays = stays(part);
            self.names.extend(name.filter(|_| stays));
            stays
        });
    }

    /// Gives the parts that were there before their names again, and what you opened or closed in them.
    pub(crate) fn follow(&mut self, before: &Self) {
        self.next += before.next;
        for name in &mut self.names {
            *name += before.next;
        }
        let mut from = 0;
        for (part, name) in self.parts.iter_mut().zip(&mut self.names) {
            let Some(at) = before.parts[from..].iter().position(|old| same(old, part)) else {
                continue;
            };
            let at = from + at;
            *name = before.names[at];
            match (part, &before.parts[at]) {
                (Part::Steps { open, .. }, Part::Steps { open: was, .. }) => *open = *was,
                (Part::Plan(plan), Part::Plan(was)) => plan.whole = was.whole,
                _ => {}
            }
            from = at + 1;
        }
    }
}

/// Whether two parts are the same one, though it may have grown since.
fn same(old: &Part, new: &Part) -> bool {
    match (old, new) {
        (Part::You { words: old, .. }, Part::You { words: new, .. }) => old == new,
        (Part::Answer(old), Part::Answer(new)) => old.first() == new.first(),
        (Part::Steps { steps: old, .. }, Part::Steps { steps: new, .. }) => {
            old.first().map(|step| &step.call) == new.first().map(|step| &step.call)
        }
        (Part::Files(_), Part::Files(_)) => true,
        (Part::Plan(old), Part::Plan(new)) => old.id == new.id,
        _ => old == new,
    }
}

impl Deref for Talk {
    type Target = [Part];

    fn deref(&self) -> &[Part] {
        &self.parts
    }
}

impl DerefMut for Talk {
    fn deref_mut(&mut self) -> &mut [Part] {
        &mut self.parts
    }
}

impl FromIterator<Part> for Talk {
    fn from_iter<T: IntoIterator<Item = Part>>(parts: T) -> Self {
        Vec::from_iter(parts).into()
    }
}

impl From<Vec<Part>> for Talk {
    fn from(parts: Vec<Part>) -> Self {
        let next = parts.len() as u64;
        Self {
            parts,
            names: (0..next).collect(),
            next,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Talk;
    use crate::session::Part;

    fn note(words: &str) -> Part {
        Part::Note(None, words.to_owned())
    }

    fn all(talk: &Talk) -> Vec<(String, Option<u64>)> {
        let words = |part: &Part| match part {
            Part::Note(_, words) => words.clone(),
            other => format!("{other:?}"),
        };
        talk.iter()
            .enumerate()
            .map(|(at, part)| (words(part), talk.name(at)))
            .collect()
    }

    #[test]
    fn a_part_keeps_its_name_whatever_happens_around_it() {
        let mut talk: Talk = ["a", "b", "c", "d"].map(note).into_iter().collect();
        talk.remove(0);
        talk.insert(0, note("new"));
        assert_eq!(talk.carry(3, 1), 1);
        talk.retain(|part| *part != note("b"));
        let named = [("new", 4), ("d", 3), ("c", 2)].map(|(words, name)| (words.to_owned(), Some(name)));
        assert_eq!(all(&talk), named);
        assert_eq!(talk.carry(0, 3), 2);
        talk.truncate(2);
        assert_eq!(all(&talk), named[1..]);
    }

    #[test]
    fn parts_that_come_again_have_the_names_they_had() {
        let before: Talk = ["a", "only here", "b"].map(note).into_iter().collect();
        let mut talk: Talk = ["a", "b", "c"].map(note).into_iter().collect();
        talk.follow(&before);
        let named = [("a", 0), ("b", 2), ("c", 5)].map(|(words, name)| (words.to_owned(), Some(name)));
        assert_eq!(all(&talk), named);
        talk.push(note("d"));
        assert_eq!(talk.name(3), Some(6));
    }
}
