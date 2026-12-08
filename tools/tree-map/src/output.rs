//! The output files: the map JSON, the report text and the preview picture.

use std::path::PathBuf;

use image::{ImageFormat, Rgb, RgbImage};
use serde_json::json;
use tree_core::frame::PixelPos;
use tree_mapping::Mapping;

use crate::args::Args;

const PANEL: u32 = 240;
const GAP: u32 = 4;
const MARGIN: f32 = 12.0;
const BACKGROUND: Rgb<u8> = Rgb([24, 24, 28]);
const SEPARATOR: Rgb<u8> = Rgb([90, 90, 90]);
const SEEN: Rgb<u8> = Rgb([90, 230, 90]);
const FILLED: Rgb<u8> = Rgb([240, 140, 40]);

/// Return the map file for the phone page.
pub fn map_json(positions: &[PixelPos]) -> String {
    let points: Vec<[i16; 3]> = positions.iter().map(|p| [p.x, p.y, p.z]).collect();
    json!({
        "format": "choinka-map",
        "version": 1,
        "unit": "mm",
        "pixels": points.len(),
        "positions": points,
    })
    .to_string()
}

/// Return the summary for the report file and for standard output.
pub fn summary(args: &Args, mapping: &Mapping) -> String {
    let report = &mapping.report;
    let mut lines = vec![
        format!("pixels: {}", args.pixels),
        format!("slot_ms: {}", args.slot_ms),
        format!("height_mm: {}", args.height_mm),
        format!("views: {}", args.views.len()),
    ];
    for (view, found) in args.views.iter().zip(&report.views) {
        lines.push(format!(
            "view: angle {} deg, file {}, found {}, missing {}",
            view.angle_deg,
            view.path.display(),
            found.found,
            found.missing
        ));
    }
    lines.push(format!("seen: {}", report.seen));
    lines.push(format!("filled: {}", report.filled));
    lines.push(format!(
        "mean_wire_error_mm: {:.1}",
        report.mean_wire_error_mm
    ));
    lines.join("\n") + "\n"
}

/// The positions of the points in one panel: front (x, z), side (y, z) and top (x, y).
type Projection = fn(&PixelPos) -> (i32, i32);
const PROJECTIONS: [Projection; 3] = [
    |p| (i32::from(p.x), i32::from(p.z)),
    |p| (i32::from(p.y), i32::from(p.z)),
    |p| (i32::from(p.x), i32::from(p.y)),
];

/// Maps the points of one panel to picture coordinates. The second axis points up.
struct Layout {
    min_u: i32,
    max_v: i32,
    scale: f32,
    offset: (f32, f32),
}

impl Layout {
    fn new(points: &[(i32, i32)]) -> Self {
        let range = |f: fn(&(i32, i32)) -> i32| {
            let (lo, hi) = points
                .iter()
                .map(f)
                .fold((i32::MAX, i32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
            (lo, hi - lo)
        };
        let ((min_u, du), (min_v, dv)) = (range(|p| p.0), range(|p| p.1));
        let inner = PANEL as f32 - 2.0 * MARGIN;
        let scale = inner / du.max(dv).max(1) as f32;
        Self {
            min_u,
            max_v: min_v + dv,
            scale,
            offset: (
                MARGIN + (inner - du as f32 * scale) / 2.0,
                MARGIN + (inner - dv as f32 * scale) / 2.0,
            ),
        }
    }

    fn place(&self, (u, v): (i32, i32)) -> (u32, u32) {
        let x = self.offset.0 + (u - self.min_u) as f32 * self.scale;
        let y = self.offset.1 + (self.max_v - v) as f32 * self.scale;
        (x as u32, y as u32)
    }
}

fn draw_dot(image: &mut RgbImage, left: u32, (x, y): (u32, u32), colour: Rgb<u8>) {
    for (dx, dy) in (0..3).flat_map(|dx| (0..3).map(move |dy| (dx, dy))) {
        image.put_pixel(left + x + dx - 1, y + dy - 1, colour);
    }
}

fn draw_panel(image: &mut RgbImage, slot: u32, project: Projection, mapping: &Mapping) {
    let left = slot * (PANEL + GAP);
    for (x, y, _) in (0..PANEL).flat_map(|x| (0..PANEL).map(move |y| (x, y, ()))) {
        image.put_pixel(left + x, y, BACKGROUND);
    }
    let points: Vec<(i32, i32)> = mapping.positions.iter().map(project).collect();
    let layout = Layout::new(&points);
    let filled_first = mapping.seen_mask.iter().zip(&points).filter(|(s, _)| !**s);
    let seen_last = mapping.seen_mask.iter().zip(&points).filter(|(s, _)| **s);
    for (&seen, &point) in filled_first.chain(seen_last) {
        draw_dot(
            image,
            left,
            layout.place(point),
            if seen { SEEN } else { FILLED },
        );
    }
}

/// Draw the front, side and top views. A seen pixel is green. A filled pixel is orange.
pub fn preview(mapping: &Mapping) -> RgbImage {
    let width = 3 * PANEL + 2 * GAP;
    let mut image = RgbImage::from_pixel(width, PANEL, SEPARATOR);
    for (slot, project) in PROJECTIONS.iter().enumerate() {
        draw_panel(&mut image, slot as u32, *project, mapping);
    }
    image
}

fn png_bytes(image: &RgbImage) -> Result<Vec<u8>, String> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .map_err(|e| e.to_string())
        .map(|()| bytes.into_inner())
}

fn write_file((path, bytes): &(PathBuf, Vec<u8>)) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Write the three files and return the summary text.
pub fn write_all(args: &Args, mapping: &Mapping) -> Result<String, String> {
    let name = |suffix: &str| PathBuf::from(format!("{}{suffix}", args.out));
    let text = summary(args, mapping);
    let files = [
        (name(".json"), map_json(&mapping.positions).into_bytes()),
        (name("-preview.png"), png_bytes(&preview(mapping))?),
        (name("-report.txt"), text.clone().into_bytes()),
    ];
    files.iter().try_for_each(write_file).map(|()| text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use serde_json::Value;
    use tree_mapping::{Report, ViewReport};

    /// The rules of the phone page (`readMapFile`, `jsonToMap`, `checkPosition`).
    fn check_map(text: &str, pixels: usize) -> Result<Vec<[i64; 3]>, String> {
        let file: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let ok = file["format"] == "choinka-map" && file["version"] == 1 && file["unit"] == "mm";
        let list = file["positions"]
            .as_array()
            .filter(|_| ok)
            .ok_or("not a map")?;
        if list.len() != pixels || file["pixels"] != pixels {
            return Err("wrong count".to_string());
        }
        list.iter().map(position).collect()
    }

    fn position(value: &Value) -> Result<[i64; 3], String> {
        let numbers: Vec<i64> = value
            .as_array()
            .ok_or("not a list")?
            .iter()
            .filter_map(|v| v.as_i64().filter(|n| i16::try_from(*n).is_ok()))
            .collect();
        numbers.try_into().map_err(|_| "bad position".to_string())
    }

    fn mapping(count: usize) -> Mapping {
        let positions: Vec<PixelPos> = (0..count as i16)
            .map(|i| PixelPos::new(100 * i - 500, 50 * i, 150 * i))
            .collect();
        Mapping {
            seen_mask: (0..count).map(|i| i % 4 != 3).collect(),
            report: Report {
                seen: count - count / 4,
                filled: count / 4,
                mean_wire_error_mm: 3.2,
                views: vec![ViewReport {
                    found: 15,
                    missing: 5,
                }],
            },
            positions,
        }
    }

    fn args(out: &str) -> Args {
        Args::parse_from([
            "tree-map",
            "--pixels",
            "20",
            "--view",
            "45.5:a.mov",
            "--out",
            out,
        ])
    }

    #[test]
    fn the_map_file_has_the_page_format() {
        let positions = mapping(20).positions;
        let read = check_map(&map_json(&positions), 20).unwrap();
        assert_eq!(read.len(), 20);
        assert_eq!(read[1], [-400, 50, 150]);
    }

    #[test]
    fn the_page_rules_refuse_a_wrong_file() {
        let text = map_json(&mapping(20).positions);
        assert!(check_map(&text, 21).is_err());
        assert!(check_map(&text.replace("choinka-map", "other"), 20).is_err());
        assert!(check_map("{", 20).is_err());
        let float = r#"{"format":"choinka-map","version":1,"unit":"mm","pixels":1,"positions":[[1.5,2,3]]}"#;
        assert!(check_map(float, 1).is_err());
        let big = float.replace("1.5", "40000");
        assert!(check_map(&big, 1).is_err());
        assert!(check_map(&float.replace("[1.5,2,3]", "7"), 1).is_err());
    }

    #[test]
    fn the_summary_lists_the_numbers() {
        let text = summary(&args("o"), &mapping(20));
        let want = "pixels: 20\nslot_ms: 120\nheight_mm: 3000\nviews: 1\n\
            view: angle 45.5 deg, file a.mov, found 15, missing 5\n\
            seen: 15\nfilled: 5\nmean_wire_error_mm: 3.2\n";
        assert_eq!(text, want);
    }

    #[test]
    fn the_preview_has_three_panels_with_two_colours() {
        let image = preview(&mapping(20));
        assert_eq!(image.dimensions(), (3 * PANEL + 2 * GAP, PANEL));
        let has = |c: Rgb<u8>| image.pixels().any(|p| *p == c);
        assert!(has(SEEN) && has(FILLED) && has(BACKGROUND) && has(SEPARATOR));
    }

    #[test]
    fn one_point_has_a_preview() {
        let mut one = mapping(2);
        one.positions = vec![PixelPos::default(); 2];
        assert!(preview(&one).pixels().any(|p| *p == SEEN));
    }

    #[test]
    fn the_three_files_are_written() {
        let dir = std::env::temp_dir().join(format!("tree-map-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let prefix = dir.join("map").display().to_string();
        let text = write_all(&args(&prefix), &mapping(20)).unwrap();
        let json = std::fs::read_to_string(format!("{prefix}.json")).unwrap();
        assert_eq!(check_map(&json, 20).unwrap().len(), 20);
        assert_eq!(
            std::fs::read_to_string(format!("{prefix}-report.txt")).unwrap(),
            text
        );
        let png = std::fs::read(format!("{prefix}-preview.png")).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_write_error_names_the_file() {
        let error = write_all(&args("/tree-map-no-such-dir/map"), &mapping(20)).unwrap_err();
        assert!(error.contains("/tree-map-no-such-dir/map.json"), "{error}");
    }
}
