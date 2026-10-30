//! UI-free image optimization pipeline for ghostpng.
//!
//! A future mobile app can depend on this crate alone. It owns presets,
//! output paths, and the encode/optimize pipeline (oxipng for PNG, plus
//! JPEG / WebP / AVIF / resize for everything else).

mod model;
mod paths;
mod pipeline;

pub use model::*;
pub use paths::*;
pub use pipeline::*;
