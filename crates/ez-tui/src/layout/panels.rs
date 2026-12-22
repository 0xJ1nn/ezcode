//! Which side panels show. Width decides until the user turns one on or off.

use crate::layout::SizeTier;

/// Cells the left panel takes.
pub const LEFT_WIDTH: u16 = 27;
/// Cells the right panel takes.
pub const RIGHT_WIDTH: u16 = 31;
/// The conversation never gets less than this because of a panel.
const LEAST_MIDDLE: u16 = 40;

/// One of the two side panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Earlier sessions.
    Left,
    /// What is happening now, to-dos and files.
    Right,
}

/// What the user chose for each panel, if anything.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Panels {
    /// The choice for the left panel.
    pub left: Option<bool>,
    /// The choice for the right panel.
    pub right: Option<bool>,
    /// The panel turned on last, which stays when there is no room for both.
    pub last: Option<Side>,
}

impl Panels {
    /// Which panels show in a window this wide, as left and right.
    pub fn shown(self, width: u16, tier: SizeTier) -> (bool, bool) {
        let left = self.left.unwrap_or(tier == SizeTier::Wide) && width >= LEFT_WIDTH + LEAST_MIDDLE;
        let right = self.right.unwrap_or(tier != SizeTier::Narrow) && width >= RIGHT_WIDTH + LEAST_MIDDLE;
        if left && right && width < LEFT_WIDTH + RIGHT_WIDTH + LEAST_MIDDLE {
            let keep_left = self.last == Some(Side::Left);
            return (keep_left, !keep_left);
        }
        (left, right)
    }

    /// Turns a panel on or off, whichever it is not now, and says which it became.
    pub fn toggle(&mut self, side: Side, width: u16, tier: SizeTier) -> bool {
        let (left, right) = self.shown(width, tier);
        let on = match side {
            Side::Left => !left,
            Side::Right => !right,
        };
        match side {
            Side::Left => self.left = Some(on),
            Side::Right => self.right = Some(on),
        }
        if on {
            self.last = Some(side);
        }
        on
    }
}

#[cfg(test)]
mod tests {
    use super::{Panels, Side};
    use crate::layout::SizeTier;
    use ez_core::LayoutMode;

    fn shown(panels: Panels, width: u16) -> (bool, bool) {
        panels.shown(width, SizeTier::resolve(width, LayoutMode::Auto))
    }

    #[test]
    fn width_decides_until_the_user_does() {
        let mut panels = Panels::default();
        assert_eq!(shown(panels, 160), (true, true));
        assert_eq!(shown(panels, 120), (false, true));
        assert_eq!(shown(panels, 80), (false, false));
        assert!(panels.toggle(Side::Left, 120, SizeTier::Medium));
        assert_eq!(shown(panels, 120), (true, true));
        assert!(!panels.toggle(Side::Right, 120, SizeTier::Medium));
        assert_eq!(shown(panels, 160), (true, false));
    }

    #[test]
    fn opening_one_closes_the_other_when_there_is_no_room_for_both() {
        let mut panels = Panels::default();
        panels.toggle(Side::Right, 80, SizeTier::Narrow);
        assert_eq!(shown(panels, 80), (false, true));
        panels.toggle(Side::Left, 80, SizeTier::Narrow);
        assert_eq!(shown(panels, 80), (true, false));
        assert_eq!(shown(panels, 120), (true, true));
        assert_eq!(shown(panels, 60), (false, false));
    }
}
