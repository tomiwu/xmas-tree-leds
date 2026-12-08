//! The command line of `tree-map`.

use std::path::PathBuf;

use clap::Parser;
use tree_core::MAX_PIXELS;
use tree_core::scan::DEFAULT_SLOT_MS;
use tree_mapping::{MAX_VIEWS, MIN_VIEWS};

/// One scan video and the direction of the camera.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewArg {
    pub angle_deg: f32,
    pub path: PathBuf,
}

/// Turn scan videos into a choinka-map file for the phone page.
///
/// The command writes PREFIX.json, PREFIX-preview.png and PREFIX-report.txt.
/// It needs `ffmpeg` and `ffprobe` on PATH (macOS: brew install ffmpeg).
#[derive(Parser, Debug)]
#[command(name = "tree-map", version)]
pub struct Args {
    /// The number of pixels on the tree (1 to 1024).
    #[arg(long, value_parser = parse_pixels)]
    pub pixels: usize,
    /// The slot time of the scan in milliseconds.
    #[arg(long, default_value_t = DEFAULT_SLOT_MS)]
    pub slot_ms: u16,
    /// The visible height of the tree in millimetres.
    #[arg(long, default_value_t = 3000.0)]
    pub height_mm: f32,
    /// The distance from the camera to the tree in millimetres.
    #[arg(long, default_value_t = 5000.0)]
    pub distance_mm: f32,
    /// A video and the camera angle in degrees, counter-clockwise from +X: ANGLE:PATH.
    /// Repeat the flag for 2 to 4 views, for example --view 0:front.mov --view 90:side.mov.
    #[arg(long = "view", value_name = "ANGLE:PATH", value_parser = parse_view, required = true)]
    pub views: Vec<ViewArg>,
    /// The path prefix of the output files.
    #[arg(long, value_name = "PREFIX")]
    pub out: String,
}

fn parse_pixels(text: &str) -> Result<usize, String> {
    let count: usize = text.parse().map_err(|_| format!("not a number: {text}"))?;
    if !(1..=MAX_PIXELS).contains(&count) {
        return Err(format!("the pixel count must be from 1 to {MAX_PIXELS}"));
    }
    Ok(count)
}

fn parse_view(text: &str) -> Result<ViewArg, String> {
    let (angle, path) = text
        .split_once(':')
        .filter(|(_, path)| !path.is_empty())
        .ok_or("use ANGLE:PATH, for example 0:front.mov")?;
    let angle_deg: f32 = angle.parse().map_err(|_| format!("bad angle: {angle}"))?;
    if !angle_deg.is_finite() {
        return Err(format!("bad angle: {angle}"));
    }
    Ok(ViewArg {
        angle_deg,
        path: PathBuf::from(path),
    })
}

impl Args {
    /// Check the number of views. Clap checks the other values.
    pub fn validate(self) -> Result<Self, String> {
        if !(MIN_VIEWS..=MAX_VIEWS).contains(&self.views.len()) {
            return Err(format!("use {MIN_VIEWS} to {MAX_VIEWS} views"));
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(extra: &[&str]) -> Result<Args, String> {
        let mut all = vec!["tree-map", "--pixels", "750", "--out", "map"];
        all.extend(extra);
        Args::try_parse_from(all)
            .map_err(|e| e.to_string())
            .and_then(Args::validate)
    }

    #[test]
    fn good_arguments_use_the_defaults() {
        let args = parse(&["--view", "0:IMG_1908.MOV"]).unwrap();
        assert_eq!((args.pixels, args.slot_ms), (750, 120));
        assert_eq!((args.height_mm, args.distance_mm), (3000.0, 5000.0));
        assert_eq!(args.out, "map");
        let view = ViewArg {
            angle_deg: 0.0,
            path: "IMG_1908.MOV".into(),
        };
        assert_eq!(args.views, vec![view]);
    }

    #[test]
    fn the_flags_change_the_values() {
        let args = parse(&[
            "--slot-ms",
            "60",
            "--height-mm",
            "2000",
            "--distance-mm",
            "4000",
            "--view",
            "0:a.mov",
            "--view",
            "90.5:b:c.mov",
        ])
        .unwrap();
        assert_eq!(
            (args.slot_ms, args.height_mm, args.distance_mm),
            (60, 2000.0, 4000.0)
        );
        assert_eq!(args.views[1].angle_deg, 90.5);
        assert_eq!(args.views[1].path, PathBuf::from("b:c.mov"));
    }

    #[test]
    fn a_wrong_number_of_views_is_refused() {
        assert!(parse(&[]).is_err());
        let five = ["--view", "0:a"].repeat(5);
        assert!(parse(&five).unwrap_err().contains("1 to 4 views"));
        assert!(
            parse(&[
                "--view", "0:a", "--view", "90:b", "--view", "180:c", "--view", "270:d"
            ])
            .is_ok()
        );
    }

    #[test]
    fn a_bad_view_is_refused() {
        for bad in ["a.mov", "0:", "x:a.mov", "inf:a.mov"] {
            assert!(parse(&["--view", bad]).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_bad_pixel_count_is_refused() {
        assert_eq!(parse_pixels("1024"), Ok(1024));
        assert!(parse_pixels("0").is_err());
        assert!(parse_pixels("1025").is_err());
        assert!(parse_pixels("many").is_err());
    }

    #[test]
    fn the_out_prefix_is_required() {
        assert!(Args::try_parse_from(["tree-map", "--pixels", "5", "--view", "0:a"]).is_err());
    }
}
