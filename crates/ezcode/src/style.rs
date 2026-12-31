//! How the window looks, as you chose it, and the file that keeps it.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::background::{TEXTURES, Texture};
use crate::look::{Look, Theme};

/// What is behind the conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Behind {
    /// Another texture each time the app opens.
    Random,
    /// Nothing.
    Nothing,
    /// The light, seen through this texture.
    Light(Texture),
}

/// The one colour that stands out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Accent {
    /// The blue of the theme.
    Blue,
    /// A pale blue.
    Ice,
    /// The colour of the text.
    Ink,
}

/// How close the lines on the left side are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spacing {
    /// With room between them.
    Comfortable,
    /// Closer.
    Compact,
}

/// Something that slides between two numbers, in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scale {
    /// How round the corners are.
    Corners,
    /// How large everything is.
    Zoom,
}

/// How the window looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Style {
    /// Its colours.
    pub theme: Theme,
    /// What is behind the conversation.
    pub behind: Behind,
    /// The colour that stands out.
    pub accent: Accent,
    /// How close the lines are.
    pub spacing: Spacing,
    /// How round the corners are, in percent of the design.
    pub corners: u8,
    /// How large everything is, in percent of the design.
    pub zoom: u8,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            theme: Theme::Silver,
            behind: Behind::Random,
            accent: Accent::Blue,
            spacing: Spacing::Comfortable,
            corners: 100,
            zoom: 100,
        }
    }
}

impl Behind {
    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Random => "Random",
            Self::Nothing => "None",
            Self::Light(texture) => texture.name(),
        }
    }

    /// Every one, in the order they are offered.
    pub fn all() -> impl Iterator<Item = Self> {
        [Self::Random, Self::Nothing]
            .into_iter()
            .chain(TEXTURES.map(Self::Light))
    }
}

impl Accent {
    /// Every accent, in the order they are offered.
    pub const ALL: [Self; 3] = [Self::Blue, Self::Ice, Self::Ink];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Blue => "ezCODE blue",
            Self::Ice => "Ice",
            Self::Ink => "No colour",
        }
    }
}

impl Spacing {
    /// Both of them.
    pub const ALL: [Self; 2] = [Self::Comfortable, Self::Compact];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Comfortable => "Comfortable",
            Self::Compact => "Compact",
        }
    }

    /// The height of a line that leads somewhere.
    pub fn line(self) -> f32 {
        match self {
            Self::Comfortable => 32.0,
            Self::Compact => 28.0,
        }
    }

    /// The room above and below the words of a session.
    pub fn session(self) -> f32 {
        match self {
            Self::Comfortable => 6.0,
            Self::Compact => 4.0,
        }
    }
}

impl Scale {
    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Corners => "Corners",
            Self::Zoom => "Zoom",
        }
    }

    /// The lowest and the highest number, as the design has them.
    pub fn ends(self) -> (u8, u8) {
        match self {
            Self::Corners => (0, 150),
            Self::Zoom => (85, 130),
        }
    }
}

impl Style {
    /// Its colours and corners.
    pub fn look(&self) -> Look {
        self.theme.look().with(self.accent, self.corners)
    }

    /// The colours of the left side, which is black in one of the light themes.
    pub fn side(&self) -> Look {
        match self.theme {
            Theme::Duo => Look::black_side().with(Accent::Blue, self.corners),
            Theme::Black | Theme::Graphite | Theme::White | Theme::Silver => self.look(),
        }
    }

    /// The number of a slider.
    pub fn scale(&self, of: Scale) -> u8 {
        match of {
            Scale::Corners => self.corners,
            Scale::Zoom => self.zoom,
        }
    }

    /// Moves a slider, as far as it goes.
    pub fn set_scale(&mut self, of: Scale, to: i32) {
        let (low, high) = of.ends();
        let to = u8::try_from(to.clamp(low.into(), high.into())).unwrap_or(high);
        match of {
            Scale::Corners => self.corners = to,
            Scale::Zoom => self.zoom = to,
        }
    }

    /// Where the look of the window is kept: beside the sessions.
    pub fn file() -> Option<PathBuf> {
        Some(ez_protocol::home::state_dir()?.join("ezcode").join("window.json"))
    }

    /// The look kept in `file`. What is missing there, or not known, is as the design has it.
    pub fn read(file: &Path) -> Self {
        let kept = std::fs::read(file).ok();
        let kept: Value = kept
            .and_then(|kept| serde_json::from_slice(&kept).ok())
            .unwrap_or_default();
        let mut style = Self::default();
        let is = |key: &str, name: &str| kept.get(key).and_then(Value::as_str) == Some(name);
        if let Some(theme) = Theme::ALL.into_iter().find(|theme| is("theme", theme.name())) {
            style.theme = theme;
        }
        if let Some(behind) = Behind::all().find(|behind| is("background", behind.name())) {
            style.behind = behind;
        }
        if let Some(accent) = Accent::ALL.into_iter().find(|accent| is("accent", accent.name())) {
            style.accent = accent;
        }
        if let Some(spacing) = Spacing::ALL.into_iter().find(|spacing| is("spacing", spacing.name())) {
            style.spacing = spacing;
        }
        for (key, scale) in [("corners", Scale::Corners), ("zoom", Scale::Zoom)] {
            let number = kept.get(key).and_then(Value::as_i64);
            if let Some(number) = number.and_then(|number| i32::try_from(number).ok()) {
                style.set_scale(scale, number);
            }
        }
        style
    }

    /// Keeps the look in `file`, which is whole at every moment.
    pub fn write(&self, file: &Path) -> io::Result<()> {
        let kept = json!({
            "theme": self.theme.name(),
            "background": self.behind.name(),
            "accent": self.accent.name(),
            "spacing": self.spacing.name(),
            "corners": self.corners,
            "zoom": self.zoom,
        });
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let beside = file.with_extension("json.new");
        std::fs::write(&beside, format!("{kept:#}\n"))?;
        std::fs::rename(&beside, file)
    }
}

/// Any texture.
pub fn any_texture() -> Texture {
    let number = RandomState::new().build_hasher().finish() as usize;
    TEXTURES.get(number % TEXTURES.len()).copied().unwrap_or(Texture::Dots)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Accent, Behind, Scale, Spacing, Style};
    use crate::background::Texture;
    use crate::look::Theme;

    fn file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ezcode-style-{}-{name}.json", std::process::id()))
    }

    #[test]
    fn a_look_is_kept_and_read_again() -> std::io::Result<()> {
        let file = file("kept");
        let style = Style {
            theme: Theme::Duo,
            behind: Behind::Light(Texture::Smoke),
            accent: Accent::Ink,
            spacing: Spacing::Compact,
            corners: 0,
            zoom: 130,
        };
        style.write(&file)?;
        assert_eq!(Style::read(&file), style);
        std::fs::remove_file(&file)
    }

    #[test]
    fn what_the_file_gets_wrong_is_as_the_design_has_it() -> std::io::Result<()> {
        let file = file("wrong");
        assert_eq!(Style::read(&file), Style::default());
        std::fs::write(
            &file,
            r#"{"theme":"Purple","accent":"Ice","zoom":4000,"corners":"round"}"#,
        )?;
        let style = Style {
            accent: Accent::Ice,
            zoom: 130,
            ..Style::default()
        };
        assert_eq!(Style::read(&file), style);
        std::fs::remove_file(&file)
    }

    #[test]
    fn a_slider_stops_at_its_ends() {
        let mut style = Style::default();
        style.set_scale(Scale::Zoom, 10);
        style.set_scale(Scale::Corners, 900);
        assert_eq!((style.zoom, style.corners), (85, 150));
    }
}
