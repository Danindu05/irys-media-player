//! Playback through libmpv: the engine thread, its events and the state
//! they describe, media sources and the video renderer.

pub mod engine;
pub mod events;
pub mod ffi;
pub mod media;
pub mod mpv;
pub mod node;
pub mod render;
pub mod state;
pub mod tracks;

/// The slowest playback speed Irys offers.
pub const MIN_SPEED: f64 = 0.25;
/// The fastest playback speed Irys offers.
pub const MAX_SPEED: f64 = 4.0;
