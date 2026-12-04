//! Find the bright spot of one lit pixel in a camera frame.
//!
//! Image coordinates: the centre of the top-left pixel is (0, 0).
//! `u` grows to the right. `v` grows downward.

/// Radius in pixels of the window for the centroid.
pub const RADIUS: f32 = 6.0;
/// The lowest score that the finder accepts.
pub const MIN_SCORE: f32 = 8.0;
/// A second peak this close to the first peak (as a ratio) makes the result unclear.
const TWIN_RATIO: f32 = 0.8;
/// The lowest noise value. It stops a divide by zero on clean images.
const NOISE_FLOOR: f32 = 0.5;
/// The centroid ignores values below the background plus this number of noise units.
const WEIGHT_SIGMAS: f32 = 2.0;
/// The number of steps that move the window to the centre of a saturated spot.
const RECENTRE_STEPS: usize = 4;

/// A grayscale image with 8 bits for each pixel.
#[derive(Clone, Copy, Debug)]
pub struct GrayImage<'a> {
    width: usize,
    height: usize,
    pixels: &'a [u8],
}

impl<'a> GrayImage<'a> {
    /// Make an image view. Return `None` when a side is zero or the length is wrong.
    pub fn new(width: usize, height: usize, pixels: &'a [u8]) -> Option<Self> {
        let size = width.checked_mul(height)?;
        if size == 0 || size != pixels.len() {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels,
        })
    }
}

/// The bright spot of one lit pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blob {
    /// Horizontal position in pixels.
    pub u: f32,
    /// Vertical position in pixels.
    pub v: f32,
    /// Peak height over noise. A higher value is a better result.
    pub score: f32,
}

/// A grid of float values.
struct Field {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

/// Mean, standard deviation and maximum of a set of values.
struct Stats {
    mean: f32,
    std: f32,
    max: f32,
}

impl Field {
    fn difference(dark: &GrayImage, lit: &GrayImage) -> Self {
        let v = (lit.pixels.iter().zip(dark.pixels))
            .map(|(&l, &d)| f32::from(l) - f32::from(d))
            .collect();
        Self {
            w: lit.width,
            h: lit.height,
            v,
        }
    }

    fn window_mean(&self, x: usize, y: usize) -> f32 {
        let (mut sum, mut count) = (0.0, 0.0);
        for yy in y.saturating_sub(1)..=(y + 1).min(self.h - 1) {
            for xx in x.saturating_sub(1)..=(x + 1).min(self.w - 1) {
                sum += self.v[yy * self.w + xx];
                count += 1.0;
            }
        }
        sum / count
    }

    fn blurred(&self) -> Self {
        let v = (0..self.v.len())
            .map(|i| self.window_mean(i % self.w, i / self.w))
            .collect();
        Self {
            w: self.w,
            h: self.h,
            v,
        }
    }

    /// Index of the first maximum value.
    fn peak(&self) -> usize {
        let mut best = 0;
        for (i, &value) in self.v.iter().enumerate() {
            if value > self.v[best] {
                best = i;
            }
        }
        best
    }

    fn distance_squared(&self, a: usize, b: usize) -> f32 {
        let dx = (a % self.w) as f32 - (b % self.w) as f32;
        let dy = (a / self.w) as f32 - (b / self.w) as f32;
        dx * dx + dy * dy
    }

    fn near(&self, i: usize, centre: usize) -> bool {
        self.distance_squared(i, centre) <= RADIUS * RADIUS
    }

    /// Move from the first maximum to the centre of the spot.
    ///
    /// A saturated spot has a flat top. The first maximum is then on the edge of the
    /// top, not at the centre. Each step takes the centroid of the values above half
    /// of the peak height. The floor is always below the start value, so the first
    /// step has a weight. A flat top with a radius above `RADIUS` still fails the
    /// twin check.
    fn recentre(&self, start: usize) -> usize {
        let floor = self.v[start] - (self.v[start] / 2.0).max(NOISE_FLOOR);
        (0..RECENTRE_STEPS).fold(start, |centre, _| {
            self.index_of(self.centroid(centre, floor), centre)
        })
    }

    /// Index of the pixel nearest to `(u, v)`. Return `fallback` when the point is not finite.
    fn index_of(&self, (u, v): (f32, f32), fallback: usize) -> usize {
        if !(u.is_finite() && v.is_finite()) {
            return fallback;
        }
        v.round() as usize * self.w + u.round() as usize
    }

    fn stats_outside(&self, centre: usize) -> Stats {
        let values: Vec<f32> = (0..self.v.len())
            .filter(|&i| !self.near(i, centre))
            .map(|i| self.v[i])
            .collect();
        stats(&values)
    }

    /// Centroid of the values above `floor` inside the radius.
    fn centroid(&self, centre: usize, floor: f32) -> (f32, f32) {
        let (mut total, mut sum_u, mut sum_v) = (0.0, 0.0, 0.0);
        for i in (0..self.v.len()).filter(|&i| self.near(i, centre)) {
            let weight = (self.v[i] - floor).max(0.0);
            total += weight;
            sum_u += weight * (i % self.w) as f32;
            sum_v += weight * (i / self.w) as f32;
        }
        (sum_u / total, sum_v / total)
    }
}

fn stats(values: &[f32]) -> Stats {
    let count = (values.len() as f32).max(1.0);
    let mean = values.iter().sum::<f32>() / count;
    let variance = values.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / count;
    let max = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    Stats {
        mean,
        std: variance.sqrt(),
        max,
    }
}

/// Find the blob of a lit pixel.
///
/// Steps: subtract the dark frame, blur 3x3, find the brightest point, move it to the
/// centre of a saturated spot, and take the weighted centroid inside `RADIUS`. Return
/// `None` when the images differ in size, when the score is below `MIN_SCORE`, or when
/// a second peak is almost as high.
pub fn find_blob(dark: &GrayImage, lit: &GrayImage) -> Option<Blob> {
    if (dark.width, dark.height) != (lit.width, lit.height) {
        return None;
    }
    let field = Field::difference(dark, lit).blurred();
    let peak = field.recentre(field.peak());
    let background = field.stats_outside(peak);
    let height = field.v[peak] - background.mean;
    let noise = background.std.max(NOISE_FLOOR);
    let score = height / noise;
    let twin = background.max - background.mean >= TWIN_RATIO * height;
    if score < MIN_SCORE || twin {
        return None;
    }
    let floor = background.mean + WEIGHT_SIGMAS * background.std;
    let (u, v) = field.centroid(peak, floor);
    Some(Blob { u, v, score })
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 120;
    const H: usize = 90;

    /// A small random number generator for repeatable noise.
    struct Lcg(u64);

    impl Lcg {
        /// A value in the range -1 to 1.
        fn next(&mut self) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
        }
    }

    fn scene(spots: &[(f32, f32, f32)], noise: f32, seed: u64) -> Vec<u8> {
        wide_scene(spots, 2.0, noise, seed)
    }

    /// Gaussian spots with the width `sigma`. Values above 255 saturate.
    fn wide_scene(spots: &[(f32, f32, f32)], sigma: f32, noise: f32, seed: u64) -> Vec<u8> {
        let mut rng = Lcg(seed);
        let mut out = Vec::with_capacity(W * H);
        for y in 0..H {
            for x in 0..W {
                let mut value = 20.0 + noise * rng.next();
                for &(u, v, amp) in spots {
                    let d2 = (x as f32 - u).powi(2) + (y as f32 - v).powi(2);
                    value += amp * (-d2 / (2.0 * sigma * sigma)).exp();
                }
                out.push(value.round().clamp(0.0, 255.0) as u8);
            }
        }
        out
    }

    fn find(dark: &[u8], lit: &[u8]) -> Option<Blob> {
        let dark = GrayImage::new(W, H, dark).unwrap();
        let lit = GrayImage::new(W, H, lit).unwrap();
        find_blob(&dark, &lit)
    }

    #[test]
    fn finds_sub_pixel_positions_with_noise() {
        let dark = scene(&[], 8.0, 1);
        for (n, &(u, v)) in [(40.0, 30.0), (60.3, 45.7), (80.5, 20.25), (15.8, 70.1)]
            .iter()
            .enumerate()
        {
            let lit = scene(&[(u, v, 120.0)], 8.0, 10 + n as u64);
            let blob = find(&dark, &lit).expect("blob");
            assert!((blob.u - u).abs() < 0.5, "u {} vs {}", blob.u, u);
            assert!((blob.v - v).abs() < 0.5, "v {} vs {}", blob.v, v);
            assert!(blob.score >= MIN_SCORE);
        }
    }

    #[test]
    fn finds_the_centre_of_a_saturated_spot() {
        let dark = scene(&[], 4.0, 1);
        for (n, &(amp, sigma)) in [(600.0, 2.0), (1000.0, 3.0)].iter().enumerate() {
            let lit = wide_scene(&[(60.3, 45.7, amp)], sigma, 4.0, 20 + n as u64);
            let blob = find(&dark, &lit).expect("blob");
            assert!((blob.u - 60.3).abs() < 0.5, "u {} sigma {}", blob.u, sigma);
            assert!((blob.v - 45.7).abs() < 0.5, "v {} sigma {}", blob.v, sigma);
        }
    }

    #[test]
    fn two_equal_saturated_spots_give_no_blob() {
        let dark = scene(&[], 4.0, 1);
        let lit = wide_scene(&[(30.0, 40.0, 1000.0), (90.0, 40.0, 1000.0)], 3.0, 4.0, 2);
        assert_eq!(find(&dark, &lit), None);
    }

    #[test]
    fn index_of_a_point_that_is_not_finite_is_the_fallback() {
        let field = Field {
            w: 4,
            h: 3,
            v: vec![0.0; 12],
        };
        assert_eq!(field.index_of((2.4, 1.6), 0), 10);
        assert_eq!(field.index_of((f32::NAN, 1.0), 7), 7);
        assert_eq!(field.index_of((1.0, f32::INFINITY), 7), 7);
    }

    #[test]
    fn removes_a_fixed_pattern_with_the_dark_frame() {
        let dark = scene(&[(30.0, 30.0, 90.0)], 2.0, 3);
        let lit = scene(&[(30.0, 30.0, 90.0), (70.0, 50.0, 60.0)], 2.0, 4);
        let blob = find(&dark, &lit).expect("blob");
        assert!((blob.u - 70.0).abs() < 0.5);
        assert!((blob.v - 50.0).abs() < 0.5);
    }

    #[test]
    fn dark_frame_gives_no_blob() {
        let dark = scene(&[], 0.0, 1);
        assert_eq!(find(&dark, &dark), None);
    }

    #[test]
    fn noise_only_gives_no_blob() {
        let dark = scene(&[], 10.0, 1);
        let lit = scene(&[], 10.0, 2);
        assert_eq!(find(&dark, &lit), None);
    }

    #[test]
    fn weak_spot_gives_no_blob() {
        let dark = scene(&[], 8.0, 1);
        let lit = scene(&[(50.0, 40.0, 4.0)], 8.0, 2);
        assert_eq!(find(&dark, &lit), None);
    }

    #[test]
    fn two_equal_spots_give_no_blob() {
        let dark = scene(&[], 4.0, 1);
        let lit = scene(&[(30.0, 40.0, 100.0), (90.0, 40.0, 100.0)], 4.0, 2);
        assert_eq!(find(&dark, &lit), None);
    }

    #[test]
    fn a_much_weaker_second_spot_is_ignored() {
        let dark = scene(&[], 4.0, 1);
        let lit = scene(&[(30.0, 40.0, 100.0), (90.0, 40.0, 25.0)], 4.0, 2);
        let blob = find(&dark, &lit).expect("blob");
        assert!((blob.u - 30.0).abs() < 0.5);
    }

    #[test]
    fn spot_at_the_image_edge_gives_a_blob() {
        let dark = scene(&[], 4.0, 1);
        let lit = scene(&[(0.0, 0.0, 120.0)], 4.0, 2);
        let blob = find(&dark, &lit).expect("blob");
        assert!(blob.u < 3.0 && blob.v < 3.0);
    }

    #[test]
    fn different_sizes_give_no_blob() {
        let small = vec![0u8; 4 * 4];
        let big = vec![0u8; 5 * 4];
        let a = GrayImage::new(4, 4, &small).unwrap();
        let b = GrayImage::new(5, 4, &big).unwrap();
        assert_eq!(find_blob(&a, &b), None);
    }

    #[test]
    fn image_checks_its_size() {
        let data = [0u8; 6];
        assert!(GrayImage::new(3, 2, &data).is_some());
        assert!(GrayImage::new(3, 3, &data).is_none());
        assert!(GrayImage::new(0, 0, &[]).is_none());
        assert!(GrayImage::new(usize::MAX, 2, &data).is_none());
    }

    #[test]
    fn stats_of_no_values_are_zero_with_no_maximum() {
        let s = stats(&[]);
        assert_eq!((s.mean, s.std), (0.0, 0.0));
        assert_eq!(s.max, f32::NEG_INFINITY);
    }
}
