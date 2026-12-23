//! How fast the model writes, from the text as it comes in.

use std::collections::VecDeque;

/// How much time one sample covers.
const SLOT_MS: u64 = 150;
/// How many samples are kept: the widest graph on screen, and a little more.
const KEEP: usize = 40;
/// How many samples the speed is averaged over, two seconds.
const RECENT: usize = 13;
/// What a token is long, on average. Providers count exactly, but only when a reply is complete.
const LETTERS_PER_TOKEN: f32 = 4.0;

/// The letters that came in over the last seconds.
#[derive(Debug, Clone, Default)]
pub struct Speed {
    letters: VecDeque<u32>,
    slot: u64,
}

impl Speed {
    /// Counts text that just came in.
    pub fn add(&mut self, text: &str, tick_ms: u64) {
        let slot = tick_ms / SLOT_MS;
        let passed = slot.saturating_sub(self.slot).min(KEEP as u64);
        self.letters.extend((0..passed).map(|_| 0));
        if self.letters.is_empty() {
            self.letters.push_back(0);
        }
        while self.letters.len() > KEEP {
            self.letters.pop_front();
        }
        self.slot = slot.max(self.slot);
        if let Some(now) = self.letters.back_mut() {
            *now = now.saturating_add(text.chars().count() as u32);
        }
    }

    /// About how many tokens a second came in over the last two seconds. `None` when nothing did.
    pub fn tokens_per_second(&self, tick_ms: u64) -> Option<u32> {
        let recent = self.last(tick_ms, RECENT);
        let letters: f32 = recent.iter().sum();
        // A reply that has just begun is measured over the time it has had.
        let begun = recent.iter().position(|letters| *letters > 0.0)?;
        let seconds = (recent.len() - begun) as f32 * SLOT_MS as f32 / 1000.0;
        let speed = (letters / LETTERS_PER_TOKEN / seconds).round() as u32;
        (speed > 0).then_some(speed)
    }

    /// The last `count` samples, each from 0 to 1 of the fastest one, smoothed over its neighbours.
    pub fn graph(&self, tick_ms: u64, count: usize) -> Vec<f32> {
        let samples = self.last(tick_ms, count + 2);
        let smooth: Vec<f32> = samples.windows(3).map(|near| near.iter().sum::<f32>() / 3.0).collect();
        let most = smooth.iter().copied().fold(1.0, f32::max);
        smooth.into_iter().map(|letters| letters / most).collect()
    }

    fn last(&self, tick_ms: u64, count: usize) -> Vec<f32> {
        let since = (tick_ms / SLOT_MS).saturating_sub(self.slot).min(count as u64) as usize;
        let from_end = |back: usize| {
            let index = back
                .checked_sub(since)
                .and_then(|back| self.letters.len().checked_sub(back + 1));
            index.and_then(|index| self.letters.get(index)).copied().unwrap_or(0) as f32
        };
        (0..count).rev().map(from_end).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Speed;

    #[test]
    fn speed_is_what_came_in_lately_and_nothing_when_it_stops() {
        let mut speed = Speed::default();
        assert_eq!(speed.tokens_per_second(9_000), None);
        // 40 letters every 100 ms are about 100 tokens a second.
        for step in 0..40 {
            speed.add(&"x".repeat(40), 10_000 + step * 100);
        }
        let now = speed.tokens_per_second(13_950).unwrap_or_default();
        assert!((90..=110).contains(&now), "{now}");
        assert_eq!(speed.tokens_per_second(16_500), None);
    }

    #[test]
    fn the_graph_moves_on_and_its_highest_point_is_one() {
        let mut speed = Speed::default();
        speed.add("a long first piece of text", 1_500);
        speed.add("short", 3_000);
        let graph = speed.graph(3_000, 27);
        assert_eq!(graph.len(), 27);
        assert!(graph.iter().any(|value| (*value - 1.0).abs() < 0.001));
        assert!(graph[26] < 0.5 && graph[20] == 0.0);
        assert!(speed.graph(60_000, 27).iter().all(|value| *value == 0.0));
    }
}
