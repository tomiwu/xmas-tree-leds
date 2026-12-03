//! Colour order on the wire. Different pixel chips expect different byte orders.

use crate::color::Rgb;

/// The order of the three colour bytes that a pixel chip reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorOrder {
    #[default]
    Rgb,
    Rbg,
    Grb,
    Gbr,
    Brg,
    Bgr,
}

/// For each order: the channel index (0 red, 1 green, 2 blue) of each wire byte.
const WIRE_INDEX: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

impl ColorOrder {
    /// Return the three wire bytes of a colour.
    pub fn wire_bytes(self, c: Rgb) -> [u8; 3] {
        let channels = [c.r, c.g, c.b];
        WIRE_INDEX[self as usize].map(|i| channels[i])
    }

    /// Write the wire bytes of all colours to `out`. Return the number of bytes written.
    ///
    /// The function stops when `out` is full. It never writes a part of a pixel.
    pub fn write_frame(self, colors: &[Rgb], out: &mut [u8]) -> usize {
        let mut written = 0;
        for (chunk, c) in out.as_chunks_mut::<3>().0.iter_mut().zip(colors) {
            *chunk = self.wire_bytes(*c);
            written += 3;
        }
        written
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_bytes_for_each_order() {
        let c = Rgb::new(1, 2, 3);
        let table = [
            (ColorOrder::Rgb, [1, 2, 3]),
            (ColorOrder::Rbg, [1, 3, 2]),
            (ColorOrder::Grb, [2, 1, 3]),
            (ColorOrder::Gbr, [2, 3, 1]),
            (ColorOrder::Brg, [3, 1, 2]),
            (ColorOrder::Bgr, [3, 2, 1]),
        ];
        for (order, bytes) in table {
            assert_eq!(order.wire_bytes(c), bytes, "{order:?}");
        }
    }

    #[test]
    fn write_frame_writes_all_pixels() {
        let colors = [Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)];
        let mut out = [0u8; 6];
        assert_eq!(ColorOrder::Grb.write_frame(&colors, &mut out), 6);
        assert_eq!(out, [2, 1, 3, 5, 4, 6]);
    }

    #[test]
    fn write_frame_stops_when_output_is_full() {
        let colors = [Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)];
        let mut out = [0u8; 5];
        assert_eq!(ColorOrder::Rgb.write_frame(&colors, &mut out), 3);
        assert_eq!(out, [1, 2, 3, 0, 0]);
    }

    #[test]
    fn default_order_is_rgb() {
        assert_eq!(ColorOrder::default(), ColorOrder::Rgb);
    }
}
