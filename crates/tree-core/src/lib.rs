//! Effects, engine and ports for the tree controller. This crate is `no_std`.

#![no_std]

/// Return the name of this crate.
pub fn crate_name() -> &'static str {
    "tree-core"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_is_tree_core() {
        assert_eq!(crate_name(), "tree-core");
    }
}
