//! The QR picture: the link as an SVG data: URL (the page's CSP already allows img-src data:).
use qrcode::{QrCode, render::svg};

/// None when the text does not fit in a QR code (a link never does not).
pub fn data_url(text: &str) -> Option<String> {
    let code = QrCode::new(text.as_bytes()).ok()?;
    let svg = code.render::<svg::Color>().min_dimensions(176, 176).quiet_zone(true).dark_color(svg::Color("#141118")).light_color(svg::Color("#ffffff")).build();
    Some(format!("data:image/svg+xml;base64,{}", crate::media::base64(svg.as_bytes())))
}

#[cfg(test)]
mod tests {
    #[test]
    fn link_becomes_svg() {
        let u = super::data_url("http://192.168.1.20:49152/0123456789abcdef0123456789abcdef").unwrap();
        assert!(u.starts_with("data:image/svg+xml;base64,"));
        assert!(u.len() > 400);
    }
}
