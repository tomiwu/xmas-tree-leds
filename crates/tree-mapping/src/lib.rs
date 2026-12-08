//! Pixel finder, view combiner and one-view cone map for the camera scan.
//!
//! This crate runs on the host and in WASM. It uses the standard library.

pub mod blob;
pub mod combine;
pub mod cone;
pub mod fill;
pub mod map;
pub mod slots;
pub mod sync;
pub mod video;

pub use blob::{Blob, GrayImage, MIN_SCORE, RADIUS, find_blob};
pub use cone::cone_points;
pub use map::{
    MAX_VIEWS, MIN_VIEWS, MapError, Mapping, Report, Scene, View, ViewReport, map_views,
};
pub use slots::{FrameInfo, SlotError, cut_slots};
pub use sync::{FLASH_MIN_STEP, find_end_flash, find_sync};
pub use video::{fit_size, mean_gray, rgba_to_gray};
