//! Tool that prints a QR code for the control page address.

fn banner() -> &'static str {
    "qr"
}

fn main() {
    println!("{}", banner());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_is_qr() {
        assert_eq!(banner(), "qr");
    }
}
