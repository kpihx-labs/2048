//! Unified backend: core logic, persistence, and shared session/ranking rules.

pub mod core;
#[cfg(not(target_arch = "wasm32"))]
pub mod display;
#[cfg(not(target_arch = "wasm32"))]
pub mod layout;
pub mod session;
#[cfg(not(target_arch = "wasm32"))]
pub mod storage;
#[cfg(not(target_arch = "wasm32"))]
pub mod ui;

pub use session::{game, Party, Source, Status};
