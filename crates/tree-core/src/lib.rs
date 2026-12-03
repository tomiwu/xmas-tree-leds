//! Effects, engine and ports for the tree controller. This crate is `no_std`.

#![no_std]

pub mod color;
pub mod config;
pub mod effect;
pub mod frame;
pub mod gamma;
pub mod order;
pub mod spiral;
pub mod storage;
pub mod vec3;

pub use color::{Hsv, Rgb, hsv_to_rgb, rgb_to_hsv};
pub use config::{Config, DataSpeed, NAME_MAX, WifiMode};
pub use effect::{EFFECTS, Effect, EffectFn, Params, find_effect, render};
pub use frame::{Frame, FrameError, MAX_PIXELS, PixelPos};
pub use gamma::GammaTable;
pub use order::ColorOrder;
pub use spiral::{MAX_LENGTH, MAX_TURNS, Positions, SpiralError, SpiralParams, spiral_positions};
pub use storage::{
    CONFIG_LEN, StorageError, decode_config, decode_positions, encode_config, encode_positions,
    positions_len,
};
pub use vec3::Vec3;
