//! Selected reference-compatible rules with explicit external input boundaries.
//!
//! This crate does not claim complete game equivalence. The differential corpus
//! identifies the admitted methods and stubbed engine services.
pub mod actions;
pub mod doors;
pub mod footstep_surface;
pub mod interior_sound;
pub mod inventory;
pub mod room_distance;
pub mod stairs;
pub mod survival;
pub mod time;
mod vectors;
pub mod wall_distance;
pub mod window_alpha;

pub use vectors::evaluate_vector;
