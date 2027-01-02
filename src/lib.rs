#[cfg(not(target_arch = "wasm32"))]
pub mod cli;
pub mod game;
#[cfg(target_arch = "wasm32")]
mod web;
