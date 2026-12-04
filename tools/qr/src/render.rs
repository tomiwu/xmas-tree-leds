//! Output files: SVG codes and the print sheet.

use qrcode::QrCode;
use qrcode::render::svg;

/// Make an SVG image of a QR code. The image has a quiet zone.
pub fn qr_svg(text: &str) -> Result<String, String> {
    let code = QrCode::new(text.as_bytes()).map_err(|e| format!("cannot make QR code: {e}"))?;
    Ok(code
        .render::<svg::Color>()
        .min_dimensions(256, 256)
        .quiet_zone(true)
        .build())
}

/// Replace the characters that HTML treats as markup.
pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Remove the XML declaration so that the SVG can go inside an HTML page.
fn inline_svg(svg: &str) -> &str {
    svg.find("<svg").map_or(svg, |start| &svg[start..])
}

/// Make the print sheet. It shows the SSID but never the password.
pub fn sheet_html(ssid: &str, page_url: &str, hotspot_svg: &str, page_svg: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<title>Choinka QR codes</title>\n\
<style>body{{font-family:sans-serif;text-align:center}}\
figure{{display:inline-block;margin:1em;width:16em}}\
figure svg{{width:100%;height:auto}}</style>\n</head>\n<body>\n\
<figure>\n{hotspot_svg}\n<figcaption>1. Join the Wi-Fi <b>{ssid}</b></figcaption>\n</figure>\n\
<figure>\n{page_svg}\n<figcaption>2. Open <b>{url}</b></figcaption>\n</figure>\n\
</body>\n</html>\n",
        ssid = escape_html(ssid),
        url = escape_html(page_url),
        hotspot_svg = inline_svg(hotspot_svg),
        page_svg = inline_svg(page_svg),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_is_valid_xml() {
        let svg = qr_svg("WIFI:T:WPA;S:Choinka;P:secret-pass;;").unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        assert_eq!(doc.root_element().tag_name().name(), "svg");
    }

    #[test]
    fn svg_fails_for_text_that_is_too_long() {
        assert!(qr_svg(&"x".repeat(4000)).is_err());
    }

    #[test]
    fn html_escape_covers_markup_characters() {
        assert_eq!(
            escape_html("<a href=\"x\">&"),
            "&lt;a href=&quot;x&quot;&gt;&amp;"
        );
    }

    #[test]
    fn sheet_shows_ssid_and_both_codes() {
        let html = sheet_html(
            "Choinka",
            "http://choinka.local",
            "<svg id=\"a\"/>",
            "<svg id=\"b\"/>",
        );
        assert!(html.contains("<b>Choinka</b>"));
        assert!(html.contains("<b>http://choinka.local</b>"));
        assert!(html.contains("<svg id=\"a\"/>"));
        assert!(html.contains("<svg id=\"b\"/>"));
    }

    #[test]
    fn sheet_has_no_xml_declaration() {
        let svg = qr_svg("http://choinka.local").unwrap();
        let html = sheet_html("Choinka", "http://choinka.local", &svg, &svg);
        assert!(!html.contains("<?xml"));
        assert_eq!(html.matches("<svg ").count(), 2);
    }

    #[test]
    fn inline_svg_keeps_text_without_svg_tag() {
        assert_eq!(inline_svg("plain"), "plain");
    }

    #[test]
    fn sheet_escapes_the_ssid() {
        let html = sheet_html("<x>", "http://choinka.local", "", "");
        assert!(html.contains("<b>&lt;x&gt;</b>"));
        assert!(!html.contains("<x>"));
    }
}
