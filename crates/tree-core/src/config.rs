//! The user configuration of the controller.

use crate::frame::MAX_PIXELS;
use crate::order::ColorOrder;

/// The longest name in bytes.
pub const NAME_MAX: usize = 32;

/// The lowest current limit in milliamperes that a command can set.
pub const CURRENT_MIN_MA: u16 = 100;
/// The highest current limit in milliamperes that a command can set.
pub const CURRENT_MAX_MA: u16 = 60_000;

/// The data speed of the pixel chips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DataSpeed {
    /// 800 kHz. Most WS2811 strings use this speed.
    #[default]
    Khz800,
    /// 400 kHz. Some 12 V strings use this speed.
    Khz400,
}

impl DataSpeed {
    /// Return the speed for a stored value, or `None` when the value is not valid.
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Khz800),
            1 => Some(Self::Khz400),
            _ => None,
        }
    }

    /// Return the speed for a number of kilohertz (800 or 400), or `None`.
    pub fn from_khz(khz: u16) -> Option<Self> {
        match khz {
            800 => Some(Self::Khz800),
            400 => Some(Self::Khz400),
            _ => None,
        }
    }

    /// Return the speed in kilohertz.
    pub fn khz(self) -> u16 {
        match self {
            Self::Khz800 => 800,
            Self::Khz400 => 400,
        }
    }
}

/// The Wi-Fi mode of the controller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WifiMode {
    /// The controller makes its own hotspot.
    #[default]
    Hotspot,
    /// The controller joins the home Wi-Fi.
    Station,
}

impl WifiMode {
    /// Return the mode for a stored value, or `None` when the value is not valid.
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Hotspot),
            1 => Some(Self::Station),
            _ => None,
        }
    }
}

/// The configuration that the controller keeps in flash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// The number of pixels. It is at most `MAX_PIXELS`.
    pub pixel_count: u16,
    pub color_order: ColorOrder,
    pub data_speed: DataSpeed,
    /// The current limit in milliamperes.
    pub current_limit_ma: u16,
    /// The highest brightness in percent. The output brightness is at most
    /// this value. A value above 100 has the same effect as 100.
    pub brightness_cap: u8,
    pub wifi_mode: WifiMode,
    /// The captive portal switch. When it is true, the hotspot answers every DNS
    /// name with its own address and redirects unknown pages to `/`.
    pub captive_portal: bool,
    /// The Snake walls switch. When it is true, a move off the grid in any
    /// direction ends the game. When it is false, the columns wrap around the tree.
    pub snake_walls: bool,
    /// The device name. It has at most `NAME_MAX` bytes.
    pub name: heapless::String<NAME_MAX>,
}

impl Config {
    /// Return true when the pixel count is within `MAX_PIXELS`.
    pub fn pixel_count_is_valid(&self) -> bool {
        usize::from(self.pixel_count) <= MAX_PIXELS
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pixel_count: 500,
            color_order: ColorOrder::default(),
            data_speed: DataSpeed::default(),
            current_limit_ma: 2000,
            brightness_cap: 100,
            wifi_mode: WifiMode::default(),
            captive_portal: true,
            snake_walls: false,
            name: heapless::String::try_from("choinka").unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_speed_from_u8() {
        assert_eq!(DataSpeed::from_u8(0), Some(DataSpeed::Khz800));
        assert_eq!(DataSpeed::from_u8(1), Some(DataSpeed::Khz400));
        assert_eq!(DataSpeed::from_u8(2), None);
    }

    #[test]
    fn data_speed_khz_round_trips() {
        for speed in [DataSpeed::Khz800, DataSpeed::Khz400] {
            assert_eq!(DataSpeed::from_khz(speed.khz()), Some(speed));
        }
        assert_eq!(DataSpeed::from_khz(0), None);
        assert_eq!(DataSpeed::from_khz(500), None);
    }

    #[test]
    fn wifi_mode_from_u8() {
        assert_eq!(WifiMode::from_u8(0), Some(WifiMode::Hotspot));
        assert_eq!(WifiMode::from_u8(1), Some(WifiMode::Station));
        assert_eq!(WifiMode::from_u8(2), None);
    }

    #[test]
    fn default_config_is_valid() {
        let config = Config::default();
        assert!(config.pixel_count_is_valid());
        assert_eq!(config.name.as_str(), "choinka");
        assert!(config.captive_portal);
        assert!(!config.snake_walls);
    }

    #[test]
    fn pixel_count_above_maximum_is_not_valid() {
        let config = Config {
            pixel_count: MAX_PIXELS as u16 + 1,
            ..Config::default()
        };
        assert!(!config.pixel_count_is_valid());
    }
}
