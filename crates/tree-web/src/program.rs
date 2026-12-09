//! The check of a program for the page and for the bot. It uses the same
//! compiler as the tree.

use tree_core::prog::{ProgError, compile};
use wasm_bindgen::prelude::*;

/// The error text: kind, line and column.
pub fn error_text(error: ProgError) -> String {
    format!(
        "{:?} at line {}, column {}",
        error.kind, error.line, error.col
    )
}

/// Compile `source`. Return an empty text when the program is good, else the
/// error with its line and column.
#[wasm_bindgen]
pub fn check_program(source: &str) -> String {
    compile(source).err().map(error_text).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_program_gives_an_empty_text() {
        for (_, source) in tree_core::prog::examples::EXAMPLES {
            assert_eq!(check_program(source), "");
        }
    }

    #[test]
    fn a_bad_program_gives_the_kind_and_the_place() {
        let text = check_program("function render3D() {\n  hsv(1, 2)\n}");
        assert_eq!(text, "WrongArgCount at line 2, column 3");
    }
}
