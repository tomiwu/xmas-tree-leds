//! Text that the QR codes hold.

/// Address of the control page in the home network and in the hotspot.
const PAGE_NAME_URL: &str = "http://choinka.local";
const PAGE_IP_URL: &str = "http://192.168.4.1";

fn needs_escape(c: char) -> bool {
    matches!(c, '\\' | ';' | ',' | ':' | '"')
}

/// Put a backslash before each special character of the Wi-Fi QR format.
pub fn escape_wifi(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if needs_escape(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Text of the QR code that joins a WPA2 Wi-Fi network.
pub fn wifi_text(ssid: &str, password: &str) -> String {
    format!(
        "WIFI:T:WPA;S:{};P:{};;",
        escape_wifi(ssid),
        escape_wifi(password)
    )
}

/// Text of the QR code that opens the control page.
pub fn page_text(use_ip: bool) -> &'static str {
    if use_ip { PAGE_IP_URL } else { PAGE_NAME_URL }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_keeps_plain_text() {
        assert_eq!(escape_wifi("Choinka 2026"), "Choinka 2026");
    }

    #[test]
    fn escape_handles_each_special_character() {
        assert_eq!(escape_wifi(r"\"), r"\\");
        assert_eq!(escape_wifi(";"), r"\;");
        assert_eq!(escape_wifi(","), r"\,");
        assert_eq!(escape_wifi(":"), r"\:");
        assert_eq!(escape_wifi("\""), "\\\"");
    }

    #[test]
    fn escape_handles_mixed_text() {
        assert_eq!(escape_wifi(r"a;b:c\d"), r"a\;b\:c\\d");
    }

    #[test]
    fn escape_keeps_non_ascii_text() {
        assert_eq!(escape_wifi("Żółw;"), r"Żółw\;");
    }

    #[test]
    fn wifi_text_has_the_standard_format() {
        assert_eq!(
            wifi_text("Choinka", "secret-pass"),
            "WIFI:T:WPA;S:Choinka;P:secret-pass;;"
        );
    }

    #[test]
    fn wifi_text_escapes_ssid_and_password() {
        assert_eq!(
            wifi_text("a;b", r#"p:w,"x\"#),
            r#"WIFI:T:WPA;S:a\;b;P:p\:w\,\"x\\;;"#
        );
    }

    #[test]
    fn page_text_uses_the_name_by_default() {
        assert_eq!(page_text(false), "http://choinka.local");
    }

    #[test]
    fn page_text_uses_the_hotspot_ip_on_request() {
        assert_eq!(page_text(true), "http://192.168.4.1");
    }
}
