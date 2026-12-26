//! Loaders and scenes as pure frame functions: ASCII 3D, a spinner and pictures.

pub mod loader;
pub mod loaders;
pub mod scenes;
pub mod sdf;

pub use loader::{Cell, Frame, Loader, Tone};

/// All loaders included in the core motion registry.
pub const ALL: &[Loader] = &[
    Loader {
        id: "torus",
        label: "Torus",
        fps: 16,
        frame: loaders::torus::frame,
    },
    Loader {
        id: "raised",
        label: "Raised cube",
        fps: 16,
        frame: loaders::raised::frame,
    },
    Loader {
        id: "braille",
        label: "Braille",
        fps: 12,
        frame: loaders::braille::frame,
    },
];

/// Looks up a registered loader by its stable identifier.
pub fn find(id: &str) -> Option<&'static Loader> {
    ALL.iter().find(|loader| loader.id == id)
}
