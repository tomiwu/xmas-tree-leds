//! Host server that serves the control page with the real engine.

fn banner() -> &'static str {
    "mock-server"
}

fn main() {
    println!("{}", banner());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_is_mock_server() {
        assert_eq!(banner(), "mock-server");
    }
}
