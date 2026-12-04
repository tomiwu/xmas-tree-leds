//! Pixel finder and view combiner for the camera scan.
//!
//! This crate runs on the host and in WASM. It uses the standard library.

pub mod blob;
pub mod sync;

pub use blob::{Blob, GrayImage, MIN_SCORE, RADIUS, find_blob};
pub use sync::{FLASH_MIN_STEP, find_sync};
