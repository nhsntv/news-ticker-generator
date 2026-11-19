//! Core of News Ticker Generator: the project model, presets, keyframes,
//! easing, timecode and the time evaluation that drives rendering.
//!
//! This crate has no I/O and no rendering; everything here is deterministic
//! and unit-tested.

pub mod color;
pub mod easing;
pub mod keyframe;
pub mod loops;
pub mod model;
pub mod parse;
pub mod presets;
pub mod timecode;
pub mod timing;

pub use color::Rgba;
pub use easing::Easing;
pub use model::*;
pub use timecode::FrameRate;
