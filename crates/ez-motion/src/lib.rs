//! Loaders and scenes as pure frame functions: ASCII 3D, spinners, pictures and progress.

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
        id: "scan",
        label: "Scan",
        fps: 16,
        frame: loaders::scan::frame,
    },
    Loader {
        id: "crew",
        label: "Crew",
        fps: 16,
        frame: loaders::crew::frame,
    },
    Loader {
        id: "links",
        label: "Links",
        fps: 16,
        frame: loaders::links::frame,
    },
    Loader {
        id: "braille",
        label: "Braille",
        fps: 12,
        frame: loaders::braille::frame,
    },
    Loader {
        id: "bar",
        label: "Bar",
        fps: 20,
        frame: loaders::bar::frame,
    },
    Loader {
        id: "decode",
        label: "Decode",
        fps: 20,
        frame: loaders::decode::frame,
    },
];

/// Looks up a registered loader by its stable identifier.
pub fn find(id: &str) -> Option<&'static Loader> {
    ALL.iter().find(|loader| loader.id == id)
}
