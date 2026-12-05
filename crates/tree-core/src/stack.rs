//! The check of the free stack of the main task (issue #70).

/// The free stack in bytes below which the boot log gives a warning.
pub const STACK_WARN_BYTES: u32 = 4096;

/// Return true when `free_bytes` of stack is below `STACK_WARN_BYTES`.
pub fn is_stack_low(free_bytes: u32) -> bool {
    free_bytes < STACK_WARN_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_is_4096_bytes() {
        assert!(is_stack_low(0));
        assert!(is_stack_low(STACK_WARN_BYTES - 1));
        assert!(!is_stack_low(STACK_WARN_BYTES));
        assert!(!is_stack_low(8192));
    }
}
