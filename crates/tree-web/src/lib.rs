//! WASM glue for the 3D preview and the mapping page.

use wasm_bindgen::prelude::*;

/// Return a short text that shows the WASM module is loaded.
#[wasm_bindgen]
pub fn hello() -> String {
    "tree-web".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_returns_crate_name() {
        assert_eq!(hello(), "tree-web");
    }
}
