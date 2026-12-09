//! Example programs. The tests, the speed test and the documentation use them.

/// A rainbow that turns around the tree and climbs.
pub const RAINBOW_SPIRAL: &str = "var t1
function beforeRender(delta) { t1 = time(0.1) }
function render3D(index, x, y, z) {
  var angle = atan2(y - 0.5, x - 0.5) / PI2
  hsv(angle + z + t1, 1, 1)
}
";

/// Fire: noise that moves up and fades at the top.
pub const FIRE: &str = "var t
function beforeRender(delta) { t = time(0.05) * 20 }
function render3D(index, x, y, z) {
  var n = noise(x * 4, y * 4, z * 6 - t)
  var v = clamp(n * 1.6 - z, 0, 1)
  hsv(0.02 + v * 0.1, 1, v * v)
}
";

/// A warm ring that goes up and down, with blue sparkles.
pub const RING_AND_SPARKLE: &str = "var h, s
function beforeRender(delta) { h = triangle(time(0.08)); s = time(0.01) }
function render3D(index, x, y, z) {
  if (abs(z - h) < 0.08) rgb(1, 0.8, 0.3)
  else hsv(0.6, 1, square(s + index * 0.618, 0.03) * 0.6)
}
";

/// All examples with a name.
pub const EXAMPLES: [(&str, &str); 3] = [
    ("rainbow_spiral", RAINBOW_SPIRAL),
    ("fire", FIRE),
    ("ring_and_sparkle", RING_AND_SPARKLE),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prog::compile;
    use std::vec::Vec;

    const DOC: &str = include_str!("../../../../docs/program.md");

    /// The `js` code blocks of the documentation.
    fn doc_blocks() -> Vec<&'static str> {
        DOC.split("```js\n")
            .skip(1)
            .filter_map(|part| part.split("```").next())
            .collect()
    }

    #[test]
    fn all_programs_in_the_documentation_compile() {
        let blocks = doc_blocks();
        assert!(blocks.len() >= 4);
        for block in blocks {
            assert!(compile(block).is_ok(), "{block}");
        }
    }

    #[test]
    fn the_documentation_has_the_examples() {
        for (name, src) in EXAMPLES {
            assert!(
                doc_blocks().contains(&src),
                "{name} is not in docs/program.md"
            );
        }
    }
}
