//! The picture on Home: one scene for each run, and the frames of it that were drawn already.

use ez_motion::Tone;
use ez_motion::scenes::{FRAMES, LOOP_MS, SCENES, Scene, pick};

/// The frame a scene starts with, and the one it rests on without motion. It has ez in sight in every scene.
const FIRST: u64 = 17;

/// A frame as characters and tones, row by row. All of them are ASCII, so a whole loop stays small.
type Kept = Box<[(u8, Tone)]>;

/// The scene of this run. A loop is drawn once; after that its frames are only looked up.
#[derive(Debug)]
pub struct HomeScene {
    scene: &'static Scene,
    size: (u16, u16),
    frames: Vec<Option<Kept>>,
}

impl HomeScene {
    /// The scene for a number drawn at random.
    pub fn new(random: u64) -> Self {
        Self::of(pick(random))
    }

    /// Always the same scene.
    pub const fn of(scene: &'static Scene) -> Self {
        Self {
            scene,
            size: (0, 0),
            frames: Vec::new(),
        }
    }

    /// The identifier of the scene.
    pub const fn id(&self) -> &'static str {
        self.scene.id
    }

    /// The columns and rows the scene fills inside a box, or none when the box is too small.
    pub fn size(&self, width: u16, height: u16) -> (u16, u16) {
        self.scene.size(width, height)
    }

    /// The number of the frame to show after `tick_ms` of motion.
    pub(crate) const fn number(tick_ms: u64) -> u64 {
        (tick_ms / (LOOP_MS / FRAMES) + FIRST) % FRAMES
    }

    /// A frame at a size given by [`HomeScene::size`].
    pub(crate) fn frame(&mut self, number: u64, size: (u16, u16)) -> &[(u8, Tone)] {
        if self.size != size {
            self.size = size;
            self.frames.clear();
        }
        self.frames.resize_with(FRAMES as usize, || None);
        let scene = self.scene;
        self.frames[(number % FRAMES) as usize].get_or_insert_with(|| {
            let frame = scene.frame(number, size.0, size.1);
            let cells = frame.rows.iter().flatten();
            cells
                .map(|cell| (u8::try_from(cell.ch).unwrap_or(b' '), cell.tone))
                .collect()
        })
    }
}

impl Default for HomeScene {
    fn default() -> Self {
        Self::of(&SCENES[0])
    }
}

#[cfg(test)]
mod tests {
    use ez_motion::scenes::{FRAMES, SCENES};

    use super::HomeScene;

    #[test]
    fn a_loop_is_kept_until_the_size_changes() {
        let mut home = HomeScene::of(&SCENES[0]);
        let size = home.size(40, 10);
        let first = home.frame(3, size).to_vec();
        assert_eq!(first.len(), usize::from(size.0) * usize::from(size.1));
        home.frame(4, size);
        assert_eq!(home.frames.iter().flatten().count(), 2);
        assert_eq!(home.frame(3 + FRAMES, size), first);
        assert_eq!(home.frames.iter().flatten().count(), 2);
        let smaller = home.size(30, 8);
        home.frame(3, smaller);
        assert_eq!(home.frames.iter().flatten().count(), 1);
    }

    #[test]
    fn every_scene_is_drawn_in_ascii() {
        for scene in &SCENES {
            let (cols, rows) = scene.size(76, 8);
            let frame = scene.frame(0, cols, rows);
            assert!(
                frame.rows.iter().flatten().all(|cell| cell.ch.is_ascii()),
                "{}",
                scene.id
            );
        }
    }
}
