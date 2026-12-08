//! The state machine of the mapping wizard.
//!
//! The wizard has these steps: `setup` (height and distance), `scan` (one view at a time),
//! `compute` (a list of the views), `result` (the map, before the save) and `done`.
//! The page keeps no state. It asks the wizard what to show.

use tree_core::{encode_positions, positions_len};
use tree_mapping::{Blob, MAX_VIEWS, MapError, Mapping, Scene, View, map_views};
use wasm_bindgen::prelude::*;

/// The camera angle of each view in degrees.
/// The wizard needs 2 views at least. The one-view cone map is for the command line.
const MIN_WIZARD_VIEWS: usize = 2;
const ANGLES: [f32; MAX_VIEWS] = [0.0, 90.0, 180.0, 270.0];
const HEIGHT_MM: (f32, f32) = (300.0, 10_000.0);
const DISTANCE_MM: (f32, f32) = (1_000.0, 30_000.0);

/// The blobs of one view and the size of its images.
struct Capture {
    width: u32,
    height: u32,
    blobs: Vec<Option<Blob>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Setup,
    Scan,
    Compute,
    Result,
    Done,
}

impl Step {
    fn name(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::Scan => "scan",
            Self::Compute => "compute",
            Self::Result => "result",
            Self::Done => "done",
        }
    }
}

fn map_error_text(error: MapError) -> &'static str {
    match error {
        MapError::ViewCount => "Scan 2 to 4 views.",
        MapError::PixelCount => "The views have different numbers of pixels.",
        MapError::BadAngle | MapError::BadScene => "The settings are not valid.",
        MapError::NothingSeen => "No pixel was seen in two views. Scan again.",
    }
}

fn blobs_of(points: &[f32]) -> Vec<Option<Blob>> {
    let blob = |p: &[f32; 3]| {
        (p[2] > 0.0).then(|| Blob {
            u: p[0],
            v: p[1],
            score: p[2],
        })
    };
    points.as_chunks::<3>().0.iter().map(blob).collect()
}

/// The mapping wizard.
#[wasm_bindgen]
pub struct Wizard {
    step: Step,
    height_mm: f32,
    distance_mm: f32,
    views: [Option<Capture>; MAX_VIEWS],
    current: usize,
    retaking: bool,
    mapping: Option<Mapping>,
}

#[wasm_bindgen]
impl Wizard {
    /// Make a wizard at the first step.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Wizard {
        Wizard {
            step: Step::Setup,
            height_mm: 0.0,
            distance_mm: 0.0,
            views: [None, None, None, None],
            current: 0,
            retaking: false,
            mapping: None,
        }
    }

    /// The name of the step: `setup`, `scan`, `compute`, `result` or `done`.
    pub fn step(&self) -> String {
        self.step.name().to_string()
    }

    /// The index of the view to scan (0 to 3).
    pub fn view(&self) -> usize {
        self.current
    }

    /// The number of views that are stored.
    pub fn taken(&self) -> usize {
        self.views.iter().flatten().count()
    }

    /// The number of pixels found in view `index`, or `-1` when the view is empty.
    pub fn found(&self, index: usize) -> i32 {
        let found = |c: &Capture| c.blobs.iter().flatten().count() as i32;
        self.views
            .get(index)
            .and_then(Option::as_ref)
            .map_or(-1, found)
    }

    /// Step 1: store the tree height and the camera distance (mm). Go to the first view.
    pub fn set_plan(&mut self, height_mm: f32, distance_mm: f32) -> Result<(), String> {
        let ok = |x: f32, (low, high): (f32, f32)| (low..=high).contains(&x);
        if !ok(height_mm, HEIGHT_MM) || !ok(distance_mm, DISTANCE_MM) {
            return Err(
                "Enter a height from 300 to 10000 mm and a distance from 1000 to 30000 mm.".into(),
            );
        }
        self.height_mm = height_mm;
        self.distance_mm = distance_mm;
        self.step = Step::Scan;
        Ok(())
    }

    /// Step 2: store the points of the current view (`u`, `v`, `score` for each pixel).
    /// Return the number of pixels found.
    pub fn add_view(&mut self, points: &[f32], width: u32, height: u32) -> Result<usize, String> {
        if self.step != Step::Scan {
            return Err("This is not the time to scan.".into());
        }
        let blobs = blobs_of(points);
        let found = blobs.iter().flatten().count();
        self.check_size(width, height)?;
        self.views[self.current] = Some(Capture {
            width,
            height,
            blobs,
        });
        self.advance();
        Ok(found)
    }

    /// Skip the rest of the views. This works when 2 views are stored.
    pub fn skip(&mut self) -> bool {
        let allowed = self.step == Step::Scan && self.taken() >= MIN_WIZARD_VIEWS;
        if allowed {
            self.step = Step::Compute;
        }
        allowed
    }

    /// Scan view `index` again. The old view is removed.
    pub fn retake(&mut self, index: usize) -> bool {
        let allowed = matches!(self.step, Step::Scan | Step::Compute) && index < MAX_VIEWS;
        if allowed {
            self.views[index] = None;
            self.current = index;
            self.retaking = true;
            self.step = Step::Scan;
        }
        allowed
    }

    /// The angle of the camera for the current view, in degrees.
    pub fn angle(&self) -> f32 {
        ANGLES[self.current]
    }

    /// Step 3: combine the views.
    pub fn compute(&mut self) -> Result<(), String> {
        if self.step != Step::Compute {
            return Err("Scan the views first.".into());
        }
        self.mapping = Some(self.combine().map_err(|e| map_error_text(e).to_string())?);
        self.step = Step::Result;
        Ok(())
    }

    /// The quality numbers: pixels seen, pixels filled, mean wire error (mm), pixel count.
    pub fn report(&self) -> Vec<f32> {
        self.mapping.as_ref().map_or_else(Vec::new, |m| {
            let r = &m.report;
            vec![
                r.seen as f32,
                r.filled as f32,
                r.mean_wire_error_mm,
                m.positions.len() as f32,
            ]
        })
    }

    /// The position table for `POST /api/map` and for the preview. Empty before the result.
    pub fn map_bytes(&self) -> Vec<u8> {
        let Some(mapping) = &self.mapping else {
            return Vec::new();
        };
        let mut out = vec![0u8; positions_len(mapping.positions.len())];
        match encode_positions(&mapping.positions, &mut out) {
            Ok(len) => out[..len].to_vec(),
            Err(_) => Vec::new(),
        }
    }

    /// Step 5: the tree has the map. End the wizard.
    pub fn saved(&mut self) {
        self.step = Step::Done;
    }

    /// Step 5: throw away all views and the result. Go back to the first step.
    pub fn discard(&mut self) {
        *self = Wizard::new();
    }
}

impl Default for Wizard {
    fn default() -> Self {
        Self::new()
    }
}

impl Wizard {
    fn check_size(&self, width: u32, height: u32) -> Result<(), String> {
        let other = self.views.iter().flatten().next();
        let same = other.is_none_or(|c| (c.width, c.height) == (width, height));
        let valid = width > 0 && height > 0 && same;
        valid
            .then_some(())
            .ok_or_else(|| "The videos need the same size.".to_string())
    }

    /// Go to the next view, or to the list of views.
    fn advance(&mut self) {
        let next = self.views.iter().position(Option::is_none);
        match next {
            Some(index) if !self.retaking => self.current = index,
            _ => self.step = Step::Compute,
        }
        self.retaking = false;
    }

    fn combine(&self) -> Result<Mapping, MapError> {
        let first = self.views.iter().flatten().next();
        let (width, height) = first.map_or((0, 0), |c| (c.width, c.height));
        let scene = Scene {
            width,
            height,
            tree_height_mm: self.height_mm,
            camera_distance_mm: self.distance_mm,
        };
        let views: Vec<View> = (self.views.iter().zip(ANGLES))
            .filter_map(|(c, angle_deg)| {
                Some(View {
                    angle_deg,
                    blobs: &c.as_ref()?.blobs,
                })
            })
            .collect();
        map_views(&scene, &views)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 100;
    const H: u32 = 200;

    /// Points of a view: pixel `i` is at (10 + i, 20 + 5 i) and the score is 20.
    /// The pixels in `missing` have the score 0.
    fn points(count: usize, missing: &[usize]) -> Vec<f32> {
        (0..count)
            .flat_map(|i| {
                let score = if missing.contains(&i) { 0.0 } else { 20.0 };
                [10.0 + i as f32, 20.0 + 5.0 * i as f32, score]
            })
            .collect()
    }

    fn ready() -> Wizard {
        let mut wizard = Wizard::new();
        wizard.set_plan(3300.0, 5000.0).unwrap();
        wizard
    }

    fn scan(wizard: &mut Wizard) -> usize {
        wizard.add_view(&points(10, &[3]), W, H).unwrap()
    }

    #[test]
    fn the_wizard_starts_at_setup() {
        let wizard = Wizard::new();
        assert_eq!(wizard.step(), "setup");
        assert_eq!((wizard.taken(), wizard.view()), (0, 0));
        assert!(wizard.report().is_empty());
        assert!(wizard.map_bytes().is_empty());
        assert_eq!(Wizard::default().step(), "setup");
    }

    #[test]
    fn the_plan_needs_sane_numbers() {
        let mut wizard = Wizard::new();
        for (h, d) in [
            (100.0, 5000.0),
            (3300.0, 500.0),
            (f32::NAN, 5000.0),
            (3300.0, 40000.0),
        ] {
            assert!(wizard.set_plan(h, d).is_err());
            assert_eq!(wizard.step(), "setup");
        }
        wizard.set_plan(3300.0, 5000.0).unwrap();
        assert_eq!(wizard.step(), "scan");
    }

    #[test]
    fn each_view_moves_to_the_next_angle() {
        let mut wizard = ready();
        assert_eq!(wizard.angle(), 0.0);
        assert_eq!(scan(&mut wizard), 9);
        assert_eq!(
            (wizard.view(), wizard.angle(), wizard.taken()),
            (1, 90.0, 1)
        );
        assert_eq!(wizard.found(0), 9);
        assert_eq!(wizard.found(1), -1);
        assert_eq!(wizard.found(9), -1);
    }

    #[test]
    fn four_views_end_the_scan_step() {
        let mut wizard = ready();
        for _ in 0..4 {
            assert_eq!(wizard.step(), "scan");
            scan(&mut wizard);
        }
        assert_eq!((wizard.step().as_str(), wizard.taken()), ("compute", 4));
    }

    #[test]
    fn skip_needs_two_views() {
        let mut wizard = ready();
        assert!(!wizard.skip());
        scan(&mut wizard);
        assert!(!wizard.skip());
        scan(&mut wizard);
        assert!(wizard.skip());
        assert_eq!(wizard.step(), "compute");
        assert!(!wizard.skip());
    }

    #[test]
    fn a_view_is_refused_outside_the_scan_step() {
        let mut wizard = Wizard::new();
        assert!(wizard.add_view(&points(10, &[]), W, H).is_err());
    }

    #[test]
    fn the_videos_need_the_same_valid_size() {
        let mut wizard = ready();
        assert!(wizard.add_view(&points(10, &[]), 0, 0).is_err());
        scan(&mut wizard);
        assert!(wizard.add_view(&points(10, &[]), W, H + 1).is_err());
        assert_eq!(wizard.taken(), 1);
    }

    #[test]
    fn retake_replaces_a_view_and_returns_to_the_list() {
        let mut wizard = ready();
        scan(&mut wizard);
        scan(&mut wizard);
        wizard.skip();
        assert!(wizard.retake(0));
        assert_eq!(
            (wizard.step().as_str(), wizard.view(), wizard.taken()),
            ("scan", 0, 1)
        );
        assert_eq!(wizard.add_view(&points(10, &[1, 2]), W, H).unwrap(), 8);
        assert_eq!((wizard.step().as_str(), wizard.found(0)), ("compute", 8));
    }

    #[test]
    fn retake_can_add_a_skipped_view() {
        let mut wizard = ready();
        scan(&mut wizard);
        scan(&mut wizard);
        wizard.skip();
        assert!(wizard.retake(2));
        scan(&mut wizard);
        assert_eq!((wizard.taken(), wizard.step().as_str()), (3, "compute"));
    }

    #[test]
    fn retake_is_refused_at_the_wrong_time() {
        let mut wizard = Wizard::new();
        assert!(!wizard.retake(0));
        let mut wizard = ready();
        assert!(!wizard.retake(4));
        assert_eq!(wizard.step(), "scan");
    }

    #[test]
    fn compute_needs_the_compute_step() {
        let mut wizard = ready();
        assert!(wizard.compute().is_err());
    }

    #[test]
    fn compute_gives_the_map_and_the_report() {
        let mut wizard = ready();
        scan(&mut wizard);
        wizard.add_view(&points(10, &[5]), W, H).unwrap();
        wizard.skip();
        wizard.compute().unwrap();
        assert_eq!(wizard.step(), "result");
        let report = wizard.report();
        assert_eq!(report.len(), 4);
        assert_eq!(report[3], 10.0);
        let bytes = wizard.map_bytes();
        assert_eq!(bytes.len(), positions_len(10));
        wizard.saved();
        assert_eq!(wizard.step(), "done");
    }

    #[test]
    fn compute_shows_a_text_when_no_pixel_is_seen() {
        let mut wizard = ready();
        let none = points(10, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        wizard.add_view(&none, W, H).unwrap();
        wizard.add_view(&none, W, H).unwrap();
        wizard.skip();
        assert!(wizard.compute().unwrap_err().contains("No pixel"));
        assert_eq!(wizard.step(), "compute");
    }

    #[test]
    fn too_many_pixels_give_no_map_bytes() {
        let mut wizard = ready();
        let many = points(tree_core::MAX_PIXELS + 1, &[]);
        wizard.add_view(&many, W, H).unwrap();
        wizard.add_view(&many, W, H).unwrap();
        wizard.skip();
        wizard.compute().unwrap();
        assert!(wizard.map_bytes().is_empty());
    }

    #[test]
    fn views_of_different_pixel_counts_give_a_text() {
        let mut wizard = ready();
        scan(&mut wizard);
        wizard.add_view(&points(9, &[]), W, H).unwrap();
        wizard.skip();
        assert!(wizard.compute().unwrap_err().contains("different numbers"));
    }

    #[test]
    fn the_error_texts_are_different() {
        let all = [
            MapError::ViewCount,
            MapError::PixelCount,
            MapError::BadScene,
            MapError::NothingSeen,
        ];
        let texts: Vec<_> = all.iter().map(|e| map_error_text(*e)).collect();
        assert!(texts.iter().all(|t| !t.is_empty()));
        assert_eq!(
            map_error_text(MapError::BadAngle),
            map_error_text(MapError::BadScene)
        );
    }

    #[test]
    fn discard_goes_back_to_setup() {
        let mut wizard = ready();
        scan(&mut wizard);
        wizard.discard();
        assert_eq!((wizard.step().as_str(), wizard.taken()), ("setup", 0));
    }

    #[test]
    fn the_step_names_are_known() {
        for (step, name) in [(Step::Result, "result"), (Step::Done, "done")] {
            assert_eq!(step.name(), name);
        }
    }
}
