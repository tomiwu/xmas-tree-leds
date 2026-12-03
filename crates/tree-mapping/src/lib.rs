//! Pixel finder and view combiner for the camera scan.

/// Return the name of this crate.
pub fn crate_name() -> &'static str {
    "tree-mapping"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_is_tree_mapping() {
        assert_eq!(crate_name(), "tree-mapping");
    }
}
