//! Combine the blobs of the views into the map. No video is needed here.

use tree_mapping::{Blob, MapError, Mapping, Scene, View, map_views};

use crate::args::Args;

/// The result of one scan video.
pub struct ViewScan {
    pub angle_deg: f32,
    /// The size of the frames after the scale down.
    pub size: (usize, usize),
    /// One entry for each pixel.
    pub blobs: Vec<Option<Blob>>,
}

fn map_error_text(error: MapError) -> &'static str {
    match error {
        MapError::ViewCount => "use 1 to 4 views",
        MapError::PixelCount => "the views have different pixel counts, or fewer than 2 pixels",
        MapError::BadAngle => "a view angle is not a number",
        MapError::BadScene => "the tree height and the camera distance must be above 0",
        MapError::NothingSeen => "no pixel was seen in two views that look in different directions",
    }
}

/// Make the map from the scans. All scans must have frames of the same size.
pub fn map_scans(args: &Args, scans: &[ViewScan]) -> Result<Mapping, String> {
    let size = scans.first().map_or((0, 0), |s| s.size);
    if scans.iter().any(|s| s.size != size) {
        return Err("the videos have frames of different sizes".to_string());
    }
    let scene = Scene {
        width: size.0 as u32,
        height: size.1 as u32,
        tree_height_mm: args.height_mm,
        camera_distance_mm: args.distance_mm,
    };
    let views: Vec<View> = scans
        .iter()
        .map(|s| View {
            angle_deg: s.angle_deg,
            blobs: &s.blobs,
        })
        .collect();
    map_views(&scene, &views).map_err(|e| map_error_text(e).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::{H, W, play_late_scan};
    use clap::Parser;

    fn args(pixels: &str) -> Args {
        Args::parse_from([
            "tree-map", "--pixels", pixels, "--view", "0:a", "--out", "o",
        ])
    }

    fn late_scan(angle_deg: f32, pixels: usize, hidden: usize) -> ViewScan {
        let blobs = play_late_scan(pixels, hidden, 120)
            .finish(pixels, 120)
            .unwrap();
        ViewScan {
            angle_deg,
            size: (W, H),
            blobs,
        }
    }

    #[test]
    fn a_late_scan_with_the_end_flash_only_maps_every_pixel() {
        let mapping = map_scans(&args("20"), &[late_scan(0.0, 20, 15)]).unwrap();
        assert_eq!(mapping.positions.len(), 20);
        assert_eq!(mapping.seen_mask.len(), 20);
        assert_eq!(mapping.report.seen, 5);
        assert_eq!(mapping.report.filled, 15);
        assert_eq!(mapping.report.views[0].found, 5);
        assert_eq!(mapping.report.views[0].missing, 15);
        let file: serde_json::Value =
            serde_json::from_str(&crate::output::map_json(&mapping.positions)).unwrap();
        assert_eq!(file["pixels"], 20);
        assert_eq!(file["positions"].as_array().unwrap().len(), 20);
    }

    #[test]
    fn no_scan_gives_a_text() {
        assert!(map_scans(&args("20"), &[]).unwrap_err().contains("1 to 4"));
    }

    #[test]
    fn the_map_errors_have_a_text() {
        let scan = late_scan(0.0, 20, 20);
        assert!(
            map_scans(&args("20"), &[scan])
                .unwrap_err()
                .contains("no pixel was seen")
        );
        let mut bad = args("20");
        bad.height_mm = 0.0;
        assert!(
            map_scans(&bad, &[late_scan(0.0, 20, 15)])
                .unwrap_err()
                .contains("above 0")
        );
        let all = [
            MapError::ViewCount,
            MapError::PixelCount,
            MapError::BadAngle,
        ];
        assert!(all.iter().all(|&e| !map_error_text(e).is_empty()));
    }

    #[test]
    fn views_with_other_frame_sizes_are_refused() {
        let mut other = late_scan(90.0, 20, 15);
        other.size = (W + 1, H);
        let error = map_scans(&args("20"), &[late_scan(0.0, 20, 15), other]).unwrap_err();
        assert!(error.contains("different sizes"));
    }

    #[test]
    fn two_views_map_every_pixel() {
        let scans = [late_scan(0.0, 20, 10), late_scan(90.0, 20, 10)];
        let mapping = map_scans(&args("20"), &scans).unwrap();
        assert_eq!(mapping.positions.len(), 20);
    }
}
