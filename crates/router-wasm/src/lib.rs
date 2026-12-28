//! Bike routing that runs in a web worker and loads the road network piece by piece.

pub mod corridor;
pub mod engine;
pub mod folder;
pub mod source;
pub mod ways;

#[cfg(target_arch = "wasm32")]
mod browser;
