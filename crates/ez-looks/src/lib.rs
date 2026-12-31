//! Theme packs and crew looks: `pack.json` validation, path confinement, state fallback, and custom file packs.

#![forbid(unsafe_code)]

pub mod pack;
pub mod resolve;

pub use pack::{CustomState, LoadedPack, LookError, LookSpec, PackManifest, PackPlace, check_safe_asset, load_packs};
pub use resolve::{ResolvedLook, create_picture_pack, resolve_state};
