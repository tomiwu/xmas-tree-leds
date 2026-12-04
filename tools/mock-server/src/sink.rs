//! A pixel sink that keeps the last frame.

use tree_core::{Frame, PixelSink};

/// The sink of the mock server. It keeps the last frame for `/api/frame`.
#[derive(Debug, Default)]
pub struct LastFrameSink {
    frame: Frame,
}

impl LastFrameSink {
    /// Return the last frame that the engine wrote.
    pub fn frame(&self) -> &Frame {
        &self.frame
    }
}

impl PixelSink for LastFrameSink {
    fn write_frame(&mut self, frame: &Frame) {
        self.frame.clone_from(frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_core::Rgb;

    #[test]
    fn keeps_only_the_last_frame() {
        let mut sink = LastFrameSink::default();
        assert!(sink.frame().pixels().is_empty());
        let mut first = Frame::new(2).unwrap();
        first.fill(Rgb::WHITE);
        sink.write_frame(&first);
        sink.write_frame(&Frame::new(3).unwrap());
        assert_eq!(sink.frame().pixels().len(), 3);
        assert_eq!(sink.frame().pixels()[0], Rgb::BLACK);
    }
}
