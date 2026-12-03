//! Effects, engine and ports for the tree controller. This crate is `no_std`.

#![no_std]

pub mod color;
pub mod frame;
pub mod gamma;
pub mod order;
pub mod vec3;

pub use color::{Hsv, Rgb, hsv_to_rgb, rgb_to_hsv};
pub use frame::{Frame, FrameError, MAX_PIXELS, PixelPos};
pub use gamma::GammaTable;
pub use order::ColorOrder;
pub use vec3::Vec3;
