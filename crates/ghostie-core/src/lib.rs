//! UI-free image optimization pipeline for Ghostie.
//!
//! A future mobile app can depend on this crate alone. It owns presets,
//! output paths, and the encode/optimize pipeline (oxipng for PNG, plus
//! JPEG / WebP / AVIF / resize for everything else).

mod config;
mod error;
mod i18n;
mod model;
mod paths;
mod pipeline;

pub use config::*;
pub use error::*;
pub use i18n::*;
pub use model::*;
pub use paths::*;
pub use pipeline::*;
