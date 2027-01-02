//! Effects, engine and ports for the tree controller. This crate is `no_std`.

#![no_std]

#[cfg(feature = "alloc")]
extern crate alloc;
#[cfg(any(test, feature = "std"))]
extern crate std;

pub mod api;
pub mod auth;
pub mod breakout;
mod breakout_game;
pub mod buf;
pub mod color;
pub mod command;
pub mod config;
pub mod cors;
pub mod dns;
pub mod effect;
mod effects_blocks;
mod effects_fireworks;
mod effects_fluid;
mod effects_kmb;
mod effects_more;
mod effects_orbits;
mod effects_planets;
mod effects_show;
mod effects_space;
mod effects_text;
mod effects_volume;
pub mod emoji;
pub mod engine;
pub mod font;
pub mod frame;
pub mod game;
pub mod gamma;
pub mod grid;
pub mod layout;
pub mod look;
pub mod map;
pub mod net;
pub mod net_info;
pub mod notes;
pub mod order;
pub mod ota;
pub mod place;
pub mod playlist;
pub mod ports;
pub mod power;
pub mod prog;
pub mod prog_run;
pub mod remote;
pub mod remote_cfg;
pub mod remote_link;
pub mod remote_state;
pub mod scan;
pub mod schedule;
pub mod scroll;
pub mod show;
pub mod snake;
pub mod speed;
pub mod spiral;
pub mod stack;
pub mod storage;
pub mod strokes;
#[cfg(any(test, feature = "std"))]
pub mod testing;
pub mod text;
pub mod vec3;
pub mod wire;

pub use auth::{Auth, AuthError, Authorization, Decision, TOKEN_KEY, TOKEN_MAX, TOKEN_MIN, Token};
pub use breakout::{Breakout, BreakoutPhase};
pub use color::{Hsv, Rgb, hsv_to_rgb, rgb_to_hsv};
pub use command::{Command, ParseError, Slot, parse};
pub use config::{Config, DataSpeed, NAME_MAX, WifiMode};
pub use dns::{DNS_MAX, DnsError, HOTSPOT_IP, PORTAL_URL, answer as dns_answer};
pub use effect::{EFFECTS, Effect, EffectFn, Params, find_effect, next_effect, render};
pub use engine::{CONFIG_KEY, Engine, Reply, Status};
pub use frame::{Frame, FrameError, MAX_PIXELS, PixelPos};
pub use game::{Game, GameKind, GamePhase};
pub use gamma::GammaTable;
pub use grid::{ALL_CELLS, CELLS, COLS, CellSet, Grid, ROWS};
pub use layout::{LAYOUT_KEY, Layout, LayoutChange, Surface, TextMode, load_layout, save_layout};
pub use look::{
    CUSTOM, LOOK_KEY, Look, PALETTES, Palette, SCALE_DEFAULT_MM, SCALE_MAX_MM, SCALE_MIN_MM,
    find_palette, load_look, save_look,
};
pub use map::{
    MAP_KEY, MAP_MAX, MapError, clear_map, default_positions, load_positions, parse_map, save_map,
};
pub use net::{
    CREDENTIALS_KEY, CREDENTIALS_LEN, Credentials, HOTSPOT_PASSWORD_KEY, HOTSPOT_SSID,
    HotspotPassword, NetError, RETRY_INTERVAL_MS, STATION_TIMEOUT_MS, WifiControl, WifiManager,
    WifiState, load_credentials, load_hotspot_password, save_credentials, save_hotspot_password,
};
pub use net_info::{Ip, NetInfo};
pub use order::ColorOrder;
pub use ota::{
    BootAction, CHIP_ID_ESP32, CHIP_ID_ESP32S3, CHUNK_LEN, OtaError, OtaWriter, SLOT_MAX, Update,
    UpdateState, VALID_WINDOW_MS, Validation, is_healthy, receive,
};
pub use playlist::{MAX_AUTO_SECONDS, Playlist};
pub use ports::{Clock, KvStore, PixelSink, StoreError, WallClock, WireSink};
pub use power::{SOFT_START_MS, effective_percent, estimate_ma, limit_power, soft_start_percent};
pub use remote::{
    CounterStore, Envelope, KeyRing, RemoteError, RemoteKey, open_envelope, seal_envelope,
};
pub use remote_cfg::{KEY_HEX_LEN, KEY_KEY, RemoteCfgError, URL_KEY, URL_MAX};
pub use remote_link::{LinkError, LinkEvent, Outcome, Remote, RemoteLink, Target};
pub use remote_state::RemoteState;
pub use scan::{Scan, ScanPhase};
pub use schedule::{
    MINUTES_PER_DAY, SCHEDULE_KEY, SCHEDULE_LEN, Schedule, ScheduleStatus, TIME_ZONE,
    load_schedule, minute_of_day, parse_time, save_schedule,
};
pub use snake::{Dir, Snake};
pub use spiral::{MAX_LENGTH, MAX_TURNS, Positions, SpiralError, SpiralParams, spiral_positions};
pub use stack::{STACK_WARN_BYTES, is_stack_low};
pub use storage::{
    CONFIG_LEN, LOOK_LEN, StorageError, decode_config, decode_look, decode_positions,
    encode_config, encode_look, encode_positions, positions_len,
};
pub use vec3::Vec3;
pub use wire::{
    FRAME_PERIOD_MS, MAX_PULSE_TICKS, RESET_US, RMT_TICK_HZ, bit_word, encode_bit, encode_frame,
    frame_airtime_us, frame_period_ms, frame_words, frame_words_len, render_step, reset_ticks,
    reset_word, rmt_word,
};
